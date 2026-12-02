use sha1::{Digest, Sha1};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Expand leading `~` and `$VAR` / `${VAR}` in `AODD_*` and `CLAUDE_HOME` env values.
pub fn expand_env_path(raw: &str) -> PathBuf {
    let mut s = raw.to_string();
    // Expand ${VAR} and $VAR
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(end) = s[i + 2..].find('}') {
                    let var = &s[i + 2..i + 2 + end];
                    if let Ok(val) = env::var(var) {
                        out.push_str(&val);
                    } else {
                        out.push_str(&s[i..i + 3 + end]);
                    }
                    i += 3 + end;
                    continue;
                }
            } else {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                if end > start {
                    let var = &s[start..end];
                    if let Ok(val) = env::var(var) {
                        out.push_str(&val);
                    } else {
                        out.push_str(&s[i..end]);
                    }
                    i = end;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    s = out;
    expand_tilde(&s)
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        return user_home();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return user_home().join(rest);
    }
    PathBuf::from(raw)
}

pub fn user_home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn env_path(key: &str) -> Option<PathBuf> {
    env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| expand_env_path(&v))
}

pub fn home() -> PathBuf {
    env_path("AODD_HOME").unwrap_or_else(|| user_home().join(".aodd"))
}

pub fn reports() -> PathBuf {
    env_path("AODD_REPORTS").unwrap_or_else(|| home().join("pending-reports"))
}

pub fn state() -> PathBuf {
    env_path("AODD_STATE").unwrap_or_else(|| home().join("state"))
}

pub fn worklog() -> PathBuf {
    env_path("AODD_WORKLOG").unwrap_or_else(|| home().join("work-log"))
}

pub fn claude_home() -> PathBuf {
    env_path("CLAUDE_HOME").unwrap_or_else(|| user_home().join(".claude"))
}

/// Memory roots: `AODD_MEMORY` (os.pathsep list), default `<home>/memory`. Mirrors `_aodd_paths.memory_dirs`.
pub fn memory_dirs() -> Vec<PathBuf> {
    let dirs: Vec<PathBuf> = env::var_os("AODD_MEMORY")
        .map(|raw| {
            env::split_paths(&raw)
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| expand_tilde(&p.to_string_lossy()))
                .collect()
        })
        .unwrap_or_default();
    if dirs.is_empty() { vec![home().join("memory")] } else { dirs }
}

/// First memory root: where new notes are written. Mirrors `_aodd_paths.memory`.
pub fn memory() -> PathBuf {
    memory_dirs().into_iter().next().unwrap_or_else(|| home().join("memory"))
}

/// Workspace dirs (where the session queue shows). Mirrors `_aodd_paths.workspace_dirs`.
pub fn workspace_dirs() -> Vec<PathBuf> {
    let dirs: Vec<PathBuf> = match env::var_os("AODD_WORKSPACE").filter(|v| !v.is_empty()) {
        Some(raw) => env::split_paths(&raw).filter(|p| !p.as_os_str().is_empty()).collect(),
        None => vec![claude_home()],
    };
    dirs.iter().map(|d| resolve_path(&expand_tilde(&d.to_string_lossy()))).collect()
}

pub fn resolve_path(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn project(cwd: Option<&Path>) -> String {
    let base = match cwd {
        Some(c) => expand_tilde(&c.to_string_lossy()),
        None => env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    let start = resolve_path(&base);
    let mut cur = Some(start.as_path());
    while let Some(d) = cur {
        if d.join(".git").exists() {
            return d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        cur = d.parent();
    }
    start
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn plans(cwd: Option<&Path>) -> PathBuf {
    let tpl = env::var("AODD_PLANS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| home().join("plans").to_string_lossy().into_owned());
    let expanded = if tpl.contains("{project}") {
        tpl.replace("{project}", &project(cwd))
    } else {
        tpl
    };
    expand_env_path(&expanded)
}

pub fn session_id(transcript: &Path) -> String {
    let stem = transcript
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if stem == "transcript" || stem == "transcript_full" {
        if let Some(parent) = transcript.parent() {
            for comp in parent.components().rev() {
                let part = comp.as_os_str().to_string_lossy();
                if !matches!(
                    part.as_ref(),
                    ".system_generated" | "logs" | "brain" | "" | "/"
                ) {
                    return part.chars().take(8).collect();
                }
            }
        }
    }
    if stem.starts_with("rollout-") && stem.len() > 8 {
        return stem
            .chars()
            .rev()
            .take(8)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
    }
    stem.chars().take(8).collect()
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(bytes);
    let res = h.finalize();
    let mut s = String::with_capacity(40);
    for b in res {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

pub fn sanitize_id(sid: &str) -> String {
    sid.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn print_lines(paths: &[PathBuf]) {
    for p in paths {
        println!("{}", p.display());
    }
}

pub fn cli(args: &[String]) -> i32 {
    let what = args.first().map(String::as_str).unwrap_or("");
    match what {
        "home" => println!("{}", home().display()),
        "reports" => println!("{}", reports().display()),
        "state" => println!("{}", state().display()),
        "worklog" => println!("{}", worklog().display()),
        "claude_home" => println!("{}", claude_home().display()),
        "memory" => println!("{}", memory().display()),
        "memory_dirs" => print_lines(&memory_dirs()),
        "workspace_dirs" => print_lines(&workspace_dirs()),
        "project" => println!("{}", project(args.get(1).map(Path::new))),
        "session_id" => match args.get(1) {
            Some(t) => println!("{}", session_id(Path::new(t))),
            None => {
                eprintln!("usage: aodd-hooks paths session_id <transcript>");
                return 1;
            }
        },
        "plans" => println!("{}", plans(args.get(1).map(Path::new)).display()),
        _ => {
            eprintln!("usage: aodd-hooks paths home|reports|state|worklog|claude_home|memory|memory_dirs|workspace_dirs|project|session_id|plans [cwd]");
            return 1;
        }
    }
    0
}
