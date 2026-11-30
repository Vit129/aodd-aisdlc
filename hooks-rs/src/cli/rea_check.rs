//! Port of `scripts/rea_check.py`: `aodd-hooks rea-check [--client <c>]... [--update]`.
//! Checks rea-agents against the latest release and each client's registration; `--update` fixes what is stale.
//! Env: AODD_REA_CMD (launcher override), AODD_REA_LATEST (skip the npm lookup; tests).
use fancy_regex::Regex;
use std::env;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

const PIN: &str = "6.8.0"; // fallback npx version when no `rea` is installed
const CLIENTS: [&str; 3] = ["claude_code", "codex", "antigravity"];
const CMD_TIMEOUT: Duration = Duration::from_secs(180);
const USAGE: &str = "usage: aodd-hooks rea-check [--client {claude_code,codex,antigravity}] [--update]";

type Version = (u64, u64, u64);

static SEMVER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)\.(\d+)\.(\d+)").unwrap());

struct Opts {
    clients: Vec<String>,
    update: bool,
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn with(base: &[String], tail: &[&str]) -> Vec<String> {
    let mut v = base.to_vec();
    v.extend(tail.iter().map(|t| t.to_string()));
    v
}

/// Last `n` characters of `s` (Python `s[-n:]`).
fn tail(s: &str, n: usize) -> String {
    let skip = s.chars().count().saturating_sub(n);
    s.chars().skip(skip).collect()
}

fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path).map(|d| d.join(name)).find(|p| {
        p.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    })
}

fn launcher() -> Option<Vec<String>> {
    if let Some(cmd) = env::var("AODD_REA_CMD").ok().filter(|s| !s.is_empty()) {
        // shortcut: whitespace split, no shell quoting (Python uses shlex.split), upgrade when a launcher path needs spaces
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    if which("rea").is_some() {
        return Some(argv(&["rea"]));
    }
    if which("npx").is_some() {
        return Some(argv(&["npx", "-y", &format!("rea-agents@{PIN}")]));
    }
    None
}

/// Runs a command; returns (exit code, stdout+stderr trimmed). Spawn failure or timeout is (1, message).
fn run(cmd: &[String]) -> (i32, String) {
    let Some((prog, args)) = cmd.split_first() else {
        return (1, "empty command".into());
    };
    let mut child = match Command::new(prog).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return (1, e.to_string()),
    };
    // Drain both pipes on threads so a chatty child cannot block on a full pipe.
    let out_t = drain(child.stdout.take());
    let err_t = drain(child.stderr.take());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if start.elapsed() >= CMD_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return (1, format!("Command '{}' timed out after {} seconds", cmd.join(" "), CMD_TIMEOUT.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => return (1, e.to_string()),
        }
    };
    let mut text = out_t.join().unwrap_or_default();
    text.extend(err_t.join().unwrap_or_default());
    (status.code().unwrap_or(1), String::from_utf8_lossy(&text).trim().to_string())
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    })
}

fn semver(text: &str) -> Option<Version> {
    let caps = SEMVER_RE.captures(text).ok()??;
    let num = |i: usize| caps.get(i).and_then(|m| m.as_str().parse::<u64>().ok());
    Some((num(1)?, num(2)?, num(3)?))
}

fn fmt(v: Option<Version>) -> String {
    v.map_or("unknown".into(), |(a, b, c)| format!("{a}.{b}.{c}"))
}

fn latest_version() -> Option<Version> {
    if let Some(v) = env::var("AODD_REA_LATEST").ok().filter(|s| !s.is_empty()) {
        return semver(&v);
    }
    which("npm")?;
    let (rc, out) = run(&argv(&["npm", "view", "rea-agents", "version"]));
    if rc == 0 { semver(&out) } else { None }
}

fn parse(args: &[String]) -> Result<Opts, (i32, String)> {
    let mut o = Opts { clients: Vec::new(), update: false };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        match flag {
            "-h" | "--help" => return Err((0, USAGE.into())),
            "--update" => o.update = true,
            "--client" => {
                let Some(v) = inline.or_else(|| it.next().cloned()) else {
                    return Err((2, format!("{USAGE}\nerror: argument --client: expected one argument")));
                };
                if !CLIENTS.contains(&v.as_str()) {
                    return Err((
                        2,
                        format!(
                            "{USAGE}\nerror: argument --client: invalid choice: '{v}' (choose from 'claude_code', 'codex', 'antigravity')"
                        ),
                    ));
                }
                o.clients.push(v);
            }
            other => return Err((2, format!("{USAGE}\nerror: unrecognized arguments: {other}"))),
        }
    }
    if o.clients.is_empty() {
        o.clients = CLIENTS.iter().map(|c| c.to_string()).collect();
    }
    Ok(o)
}

pub fn check(args: &[String], out: &mut impl Write) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err((0, msg)) => {
            let _ = writeln!(out, "{msg}");
            return 0;
        }
        Err((code, msg)) => {
            eprintln!("{msg}");
            return code;
        }
    };
    let Some(mut rea) = launcher() else {
        let _ = writeln!(out, "FAIL  neither rea nor npx found; install Node, then ./install.sh");
        return 1;
    };

    let mut problems = 0;
    let (rc, text) = run(&with(&rea, &["--version"]));
    let have = if rc == 0 { semver(&text) } else { None };
    let want = latest_version();
    let _ = writeln!(out, "rea     installed {}, latest {}", fmt(have), fmt(want));

    let mut updated = false;
    if let (Some(h), Some(w)) = (have, want) {
        if h < w {
            problems += 1;
            let _ = writeln!(out, "STALE   a newer rea-agents exists");
            if o.update {
                if which("npm").is_none() {
                    let _ = writeln!(out, "FAIL    npm not found, cannot update");
                } else {
                    let (rc, text) = run(&argv(&["npm", "install", "-g", &format!("rea-agents@{}", fmt(Some(w)))]));
                    updated = rc == 0;
                    if updated {
                        let _ = writeln!(out, "ok      updated");
                    } else {
                        let _ = writeln!(out, "FAIL    npm install failed: {}", tail(&text, 300));
                    }
                    rea = launcher().unwrap_or(rea); // the global `rea` now exists
                }
            }
        }
    }

    for c in &o.clients {
        let (rc, text) = run(&with(&rea, &["doctor", "--client", c]));
        if rc == 0 && !updated {
            let _ = writeln!(out, "ok      {c}");
            continue;
        }
        problems += 1;
        let _ = writeln!(out, "FIX     {c}: doctor exit {rc}: {}", tail(&text, 200));
        if o.update {
            let (rc, text) = run(&with(&rea, &["setup", "--client", c, "--yes"]));
            if rc == 0 {
                let _ = writeln!(out, "        setup ok");
            } else {
                let _ = writeln!(out, "        setup FAILED: {}", tail(&text, 200));
            }
        }
    }
    if problems > 0 && !o.update { 1 } else { 0 }
}

pub fn run_cli(args: &[String]) -> i32 {
    check(args, &mut std::io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Port of scripts/test_rea_check.py: stub `rea` script, no network, no real rea.
    #[test]
    fn rea_check_flow() {
        let t = env::temp_dir().join(format!("aodd-rea-check-{}", std::process::id()));
        fs::create_dir_all(&t).unwrap();
        let log = t.join("log");
        let stub = t.join("rea");
        fs::write(
            &stub,
            format!(
                "#!/bin/sh\necho \"$@\" >> \"{}\"\n[ \"$1\" = \"--version\" ] && echo \"rea 6.4.0\"\n[ \"$1\" = doctor ] && [ \"$3\" = codex ] && exit 3\nexit 0\n",
                log.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
        unsafe { env::set_var("AODD_REA_CMD", &stub) };

        let go = |args: &[&str], latest: &str| {
            unsafe { env::set_var("AODD_REA_LATEST", latest) };
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let mut buf = Vec::new();
            let rc = check(&args, &mut buf);
            (rc, String::from_utf8(buf).unwrap())
        };

        // current, codex unregistered: report only, exit 1
        let (rc, out) = go(&[], "6.4.0");
        assert!(rc == 1 && out.contains("ok      claude_code") && out.contains("FIX     codex") && !out.contains("STALE"), "{out}");
        assert!(!fs::read_to_string(&log).unwrap().contains("setup"), "read-only run must not run setup");
        let (rc, out) = go(&["--client", "claude_code"], "6.4.0");
        assert_eq!(rc, 0, "{out}");
        // stale: flagged, still read-only
        let (rc, out) = go(&["--client", "claude_code"], "6.5.0");
        assert!(rc == 1 && out.contains("STALE"), "{out}");
        // no newer version: only the failing client is re-set-up
        fs::write(&log, "").unwrap();
        let (rc, out) = go(&["--update"], "6.4.0");
        let logged = fs::read_to_string(&log).unwrap();
        assert!(rc == 0 && logged.matches("setup --client codex --yes").count() == 1 && !logged.contains("setup --client claude_code"), "{out} {logged}");
        assert_eq!(semver("rea 6.8.0"), Some((6, 8, 0)));
        assert_eq!(semver("x"), None);

        let _ = fs::remove_dir_all(&t);
    }
}
