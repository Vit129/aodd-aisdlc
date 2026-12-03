//! Shared project memory at session start and before finishing. Port of project-memory.py.
//!
//!   aodd-hooks memory project-memory start [--runtime claude|codex]  SessionStart: inject the central INDEX
//!   aodd-hooks memory project-memory stop  [--runtime claude|codex]  Stop: ask ONCE per session to record knowledge
//!
//! Only Personal projects and tool workspaces; Company, unknown paths and the vault repo itself are skipped.
//! The hook never reads transcript text: it snapshots git state (HEAD + status hash) and file mtimes, then asks
//! the model to call the `memory_write` MCP tool. Stop fires only when the repo changed since the snapshot AND
//! no note in the project's memory dir was written since; the per-session marker is written before the block is
//! returned, so it cannot loop. Decisions and per-session markers go to <vault>/.state/project-memory/ (gitignored).
//! Disable with CLAUDE_PROJECT_MEMORY=0 (stop only, as before). Fails open.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{files_under, is_md, stdin_json, vault};
use crate::{common, paths};

const KEEP_DAYS: u64 = 14;

/// Gitignored state at the vault repo root, next to `memory-vault/`. None without a configured vault.
fn state_dir() -> Option<PathBuf> {
    vault::repo().map(|r| r.join(".state").join("project-memory"))
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn value_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn sid(p: &Value) -> String {
    let raw = value_str(p.get("session_id")).or_else(|| value_str(p.get("conversationId"))).unwrap_or_default();
    paths::sanitize_id(&raw).chars().take(120).collect()
}

fn cwd(p: &Value) -> String {
    value_str(p.get("cwd"))
        .or_else(|| value_str(p.get("workspacePaths").and_then(|w| w.get(0))))
        .unwrap_or_else(|| std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default())
}

fn log(runtime: &str, mode: &str, sid: &str, decision: &str, why: &str) {
    // No vault layout: the hook is inert, so it writes nothing, not even this log (no agent-memory/ dir on a fresh machine).
    if !vault::enabled() {
        return;
    }
    let Some(dir) = state_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let short: String = sid.chars().take(12).collect();
    let line = format!(
        "{} {runtime} {mode} {} {decision}: {why}\n",
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"),
        if short.is_empty() { "-" } else { &short }
    );
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("decisions.log")) {
        let _ = f.write_all(line.as_bytes());
    }
}

fn git_state(root: &Path) -> (String, String) {
    let head = common::run_git(root, &["rev-parse", "HEAD"]).trim().to_string();
    let status = common::run_git(root, &["status", "--porcelain"]);
    let digest = Sha256::digest(status.as_bytes());
    (head, digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn session_file(sid: &str) -> Option<PathBuf> {
    state_dir().map(|d| d.join("sessions").join(format!("{sid}.json")))
}

fn personal_root(cwd: &str) -> Result<PathBuf, String> {
    let (kind, _) = vault::classify(Path::new(cwd));
    if kind != "personal" && kind != "workspace" {
        return Err(format!("{kind} path, central memory not used"));
    }
    Ok(vault::checkout_root(Path::new(cwd)))
}

fn snapshot(p: &Value) {
    let s = sid(p);
    let Ok(root) = personal_root(&cwd(p)) else { return };
    let Some(f) = session_file(&s) else { return };
    if s.is_empty() || f.exists() {
        return;
    }
    let (head, status) = git_state(&root);
    if let Some(parent) = f.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let st = json!({"start": now(), "root": root.to_string_lossy(), "head": head, "status": status, "nudged": false});
    let _ = fs::write(f, st.to_string());
}

fn prune() {
    let cutoff = SystemTime::now() - std::time::Duration::from_secs(KEEP_DAYS * 86400);
    let Some(dir) = state_dir() else { return };
    for f in files_under(&dir.join("sessions")) {
        if f.extension().is_some_and(|e| e == "json")
            && fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|t| t < cutoff)
        {
            let _ = fs::remove_file(f);
        }
    }
}

pub fn start_context(p: &Value, runtime: &str) -> Option<String> {
    let s = sid(p);
    let root = match personal_root(&cwd(p)) {
        Ok(r) => r,
        Err(why) => {
            log(runtime, "start", &s, "skip", &why);
            return None;
        }
    };
    let ctx = match vault::context(&root.to_string_lossy()) {
        Ok(c) => c,
        Err(why) => {
            log(runtime, "start", &s, "skip", &why);
            return None;
        }
    };
    snapshot(p);
    prune();
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    log(runtime, "start", &s, "context", &format!("{} chars for {name}", super::clen(&ctx)));
    Some(ctx)
}

pub fn stop_reason(p: &Value, runtime: &str) -> Option<String> {
    let s = sid(p);
    if std::env::var("CLAUDE_PROJECT_MEMORY").ok().as_deref() == Some("0") {
        return None;
    }
    if s.is_empty() {
        log(runtime, "stop", &s, "allow", "no session id");
        return None;
    }
    let Some(f) = session_file(&s) else { return None };
    let Some(mut st) = fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        log(runtime, "stop", &s, "allow", "no session snapshot (not a Personal project, or started before the hook)");
        return None;
    };
    if st["nudged"].as_bool().unwrap_or(false) {
        log(runtime, "stop", &s, "allow", "already asked once this session");
        return None;
    }
    let root = PathBuf::from(st["root"].as_str()?);
    let (head, status) = git_state(&root);
    let change = if st["head"].as_str() != Some(&head) {
        "new commits"
    } else if st["status"].as_str() != Some(&status) {
        "uncommitted edits"
    } else {
        log(runtime, "stop", &s, "allow", "no repo change since session start, nothing to record");
        return None;
    };
    let (name, dir) = match vault::target(&root.to_string_lossy()) {
        Ok(t) => t,
        Err(why) => {
            log(runtime, "stop", &s, "allow", &why);
            return None;
        }
    };
    let start = st["start"].as_f64().unwrap_or(0.0);
    let written = files_under(&dir).iter().any(|x| {
        is_md(&x.to_string_lossy())
            && fs::metadata(x).and_then(|m| m.modified()).ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .is_some_and(|d| d.as_secs_f64() >= start)
    });
    if dir.is_dir() && written {
        log(runtime, "stop", &s, "allow", "project memory already updated this session");
        return None;
    }
    st["nudged"] = json!(true); // marker first: a second stop always passes, whatever the model does
    let _ = fs::write(&f, st.to_string());
    log(runtime, "stop", &s, "block", &format!("{change} in {name}, no memory note written yet"));
    Some(format!(
        "[project-memory] This session changed {name} ({change}). Before finishing, record what the next AI should know in the shared project memory: use the `memory` MCP tools if available (`memory_find` first to reuse a topic, then `memory_write` with cwd=\"{}\", source_ai=\"{runtime}\"), otherwise write the distilled note directly to markdown under $AODD_VAULT_REPO/memory-vault/{name}/knowledge/<topic>.md, one distilled decision / fact / issue / fix / open item with status and evidence (file:line, command + result, commit). Never paste chat text, prompts or secrets. If nothing here is durable, reply with one line `memory: nothing — <reason>` and finish. This reminder appears once per session.",
        root.display()
    ))
}

pub fn run(args: &[String]) -> i32 {
    let mode = args.first().map(String::as_str).unwrap_or("");
    let runtime = args.iter().position(|a| a == "--runtime").and_then(|i| args.get(i + 1)).map_or("claude", String::as_str);
    let Some(p) = stdin_json().filter(Value::is_object) else {
        log(runtime, mode, "", "skip", "malformed payload");
        return 0;
    };
    match mode {
        "start" => {
            if let Some(ctx) = start_context(&p, runtime) {
                println!("{}", json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": ctx}}));
            }
        }
        "stop" if p.get("stop_hook_active").is_none_or(|v| !v.as_bool().unwrap_or(false)) => {
            if let Some(reason) = stop_reason(&p, runtime) {
                println!("{}", json!({"decision": "block", "reason": reason}));
            }
        }
        _ => {}
    }
    0
}
