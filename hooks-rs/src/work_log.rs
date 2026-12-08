use chrono::Local;
use fancy_regex::Regex;
use glob::Pattern;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::{common, paths, transcript_signals};

static JUNK_OWNER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(tmp\w*|output|worktrees|agent-[0-9a-f]{8,})$").unwrap());

fn tokens(transcript: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(f) = File::open(transcript) else {
        return 0;
    };
    for line in BufReader::new(f).lines().map_while(Result::ok) {
        let Ok(data) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(u) = data
            .get("message")
            .and_then(|m| m.get("usage"))
            .and_then(Value::as_object)
        {
            for k in [
                "input_tokens",
                "output_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ] {
                total += u.get(k).and_then(Value::as_u64).unwrap_or(0);
            }
        }
        total += data.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
        total += data.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
    }
    total
}

fn skipped(real: &Path) -> bool {
    let raw = env::var("AODD_WORKLOG_SKIP").unwrap_or_default();
    let real_s = real.to_string_lossy();
    raw.split(':')
        .filter(|g| !g.is_empty())
        .any(|g| {
            let pat_s = paths::expand_env_path(g).to_string_lossy().into_owned();
            Pattern::new(&pat_s)
                .map(|p| p.matches(&real_s))
                .unwrap_or(false)
        })
}

fn project_of(cwd: &str) -> Option<String> {
    let real = paths::resolve_path(&paths::expand_tilde(cwd));
    let temp_dir = paths::resolve_path(&env::temp_dir());
    let tmp_root = paths::resolve_path(Path::new("/tmp"));
    let var_folders = paths::resolve_path(Path::new("/private/var/folders"));
    if real.starts_with(&temp_dir)
        || real.starts_with(&tmp_root)
        || real.starts_with(&var_folders)
        || skipped(&real)
    {
        return None;
    }
    let common_dir = common::run_git(
        &real,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let common_dir = common_dir.trim();
    if common_dir.ends_with("/.git") {
        Path::new(common_dir)
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    } else {
        real.file_name().map(|n| n.to_string_lossy().into_owned())
    }
}

fn entry(payload: &Value) -> Option<Value> {
    let sid = payload
        .get("session_id")
        .or_else(|| payload.get("conversationId"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let t_str = payload
        .get("transcript_path")
        .or_else(|| payload.get("transcriptPath"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let transcript = Path::new(t_str);
    if sid.is_empty() || !transcript.is_file() {
        return None;
    }
    let (n, _, signals, _) = transcript_signals::scan(transcript, 0);
    let owner_dir = payload
        .get("cwd")
        .and_then(Value::as_str)
        .or_else(|| {
            payload
                .get("workspacePaths")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
        })
        .map(str::to_string)
        .unwrap_or_else(|| {
            env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .to_string_lossy()
                .into_owned()
        });
    let owner = project_of(&owner_dir)?;
    let ts = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    Some(json!({
        "ts": ts,
        "session": sid,
        "owner": owner,
        "tokens": tokens(transcript),
        "tool_calls": n,
        "signals": signals
    }))
}

fn log_dir(e: &mut Value) -> PathBuf {
    let log_d = paths::worklog();
    let fallback_d = paths::state().join("work-log");
    let has_env = env::var("AODD_WORKLOG")
        .ok()
        .is_some_and(|v| !v.is_empty());
    let parent_exists = log_d.parent().is_some_and(Path::exists);
    if has_env && !parent_exists && fallback_d != log_d {
        let missing = log_d
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(obj) = e.as_object_mut() {
            obj.insert("note".to_string(), Value::String(format!("fallback: {missing} missing")));
        }
        return fallback_d;
    }
    log_d
}

fn last_snapshots(month: &str) -> HashMap<String, Value> {
    let log_d = paths::worklog();
    let fallback_d = paths::state().join("work-log");
    let mut last = HashMap::new();
    for p in [
        log_d.join(format!("{month}.jsonl")),
        fallback_d.join(format!("{month}.jsonl")),
    ] {
        let Ok(txt) = fs::read_to_string(&p) else {
            continue;
        };
        for line in txt.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(sid) = v.get("session").and_then(Value::as_str) {
                last.insert(sid.to_string(), v);
            }
        }
    }
    last
}

fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn report(month: &str) -> String {
    let log_d = paths::worklog();
    let fallback_d = paths::state().join("work-log");
    if !log_d.join(format!("{month}.jsonl")).is_file()
        && !fallback_d.join(format!("{month}.jsonl")).is_file()
    {
        return format!("no work log for {month}");
    }
    let mut last = last_snapshots(month);
    let mut parts = month.split('-');
    let y: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(2026);
    let m: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let prev_month = if m == 1 {
        format!("{}-12", y - 1)
    } else {
        format!("{y}-{:02}", m - 1)
    };
    let prev = last_snapshots(&prev_month);
    for (sid, e) in &mut last {
        if let Some(pe) = prev.get(sid) {
            let cur_t = e.get("tokens").and_then(Value::as_u64).unwrap_or(0);
            let prev_t = pe.get("tokens").and_then(Value::as_u64).unwrap_or(0);
            if let Some(obj) = e.as_object_mut() {
                obj.insert(
                    "tokens".to_string(),
                    Value::from(cur_t.saturating_sub(prev_t)),
                );
            }
        }
    }
    let mut by: HashMap<String, (u64, u64, u64)> = HashMap::new();
    for e in last.values() {
        let owner = e.get("owner").and_then(Value::as_str).unwrap_or("");
        if JUNK_OWNER_RE.is_match(owner).unwrap_or(false) {
            continue;
        }
        let tok = e.get("tokens").and_then(Value::as_u64).unwrap_or(0);
        let has_sig = e
            .get("signals")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        let entry = by.entry(owner.to_string()).or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += tok;
        if has_sig {
            entry.2 += 1;
        }
    }
    let mut rows_vec: Vec<(String, (u64, u64, u64))> = by.into_iter().collect();
    rows_vec.sort_by(|a, b| b.1.1.cmp(&a.1.1));
    let mut out = vec![
        format!("# Work Log {month}"),
        String::new(),
        "| owner | sessions | tokens | sessions w/ rework |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    for (o, (s, t, c)) in rows_vec {
        out.push(format!("| {o} | {s} | {} | {c} |", format_commas(t)));
    }
    out.join("\n")
}

pub fn record(payload: &Value) {
    if env::var("CLAUDE_WORK_LOG").ok().as_deref() == Some("0") {
        return;
    }
    let Some(mut e) = entry(payload) else {
        return;
    };
    let d = log_dir(&mut e);
    if fs::create_dir_all(&d).is_err() {
        return;
    }
    let month = e
        .get("ts")
        .and_then(Value::as_str)
        .map(|s| &s[..7])
        .unwrap_or("unknown");
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(d.join(format!("{month}.jsonl")))
    {
        let _ = writeln!(f, "{e}");
    }
}

pub fn run(args: &[String]) {
    if args.first().map(String::as_str) == Some("--report") {
        let month = args
            .get(1)
            .cloned()
            .unwrap_or_else(|| Local::now().format("%Y-%m").to_string());
        println!("{}", report(&month));
        return;
    }
    if env::var("CLAUDE_WORK_LOG").ok().as_deref() == Some("0") {
        return;
    }
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    record(&payload);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static WORKLOG_ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn skipped_expands_home_env_var() {
        let _guard = WORKLOG_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_home = env::var_os("HOME");
        let prev_skip = env::var_os("AODD_WORKLOG_SKIP");
        unsafe {
            env::set_var("HOME", "/h");
            env::set_var("AODD_WORKLOG_SKIP", "$HOME/.copilot:$HOME/.copilot/*");
        }
        assert!(skipped(Path::new("/h/.copilot/x")));
        assert!(!skipped(Path::new("/h/Git/Personal/x")));
        unsafe {
            match prev_home {
                Some(v) => env::set_var("HOME", v),
                None => env::remove_var("HOME"),
            }
            match prev_skip {
                Some(v) => env::set_var("AODD_WORKLOG_SKIP", v),
                None => env::remove_var("AODD_WORKLOG_SKIP"),
            }
        }
    }
}
