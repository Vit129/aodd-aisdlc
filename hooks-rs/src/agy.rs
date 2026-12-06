//! Antigravity lifecycle adapter: `aodd-hooks agy <start|pre|post|stop>`.
//! Translates Antigravity's JSON contract to the Claude hook payload, runs the matching
//! `aodd-hooks` subcommand (this same binary) and answers in Antigravity's shape. Fails open.
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::paths;
use crate::skill_capture_nudge::{
    CORRECTION_RE, DOC, FIX_COMMIT_RE, MIN_TOOL_CALLS, SKILL_BASH_WRITE_RE, SKILL_FILE_RE,
    SKILL_MD_RE, extract_text, first_n_chars,
};

const EDIT_TOOLS: [&str; 8] = [
    "write_to_file",
    "write_file",
    "replace_file_content",
    "edit_file",
    "multi_replace_file_content",
    "Write",
    "Edit",
    "MultiEdit",
];

/// Python truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `d.get(k) or default`
fn get_or(d: &Value, k: &str, default: Value) -> Value {
    match d.get(k) {
        Some(v) if truthy(v) => v.clone(),
        _ => default,
    }
}

/// `d.get(a) or d.get(b) or default`
fn first_truthy(d: &Value, keys: &[&str], default: Value) -> Value {
    keys.iter()
        .find_map(|k| d.get(*k).filter(|v| truthy(v)).cloned())
        .unwrap_or(default)
}

fn first_str(d: &Value, keys: &[&str]) -> String {
    first_truthy(d, keys, json!("")).as_str().unwrap_or("").to_string()
}

pub fn to_claude_payload(agy: &Value) -> Value {
    let tool_call = get_or(agy, "toolCall", json!({}));
    let name = tool_call.get("name").and_then(Value::as_str).unwrap_or("");
    let args = get_or(&tool_call, "args", json!({}));
    let arg = |k: &str| args.get(k).cloned().unwrap_or_else(|| json!(""));
    let mut tool_name = if name.is_empty() {
        agy.get("tool_name").cloned().unwrap_or_else(|| json!(""))
    } else {
        json!(name)
    };
    let mut tool_input = if truthy(&args) {
        args.clone()
    } else {
        get_or(agy, "tool_input", json!({}))
    };
    match name {
        "run_command" => {
            tool_name = json!("Bash");
            tool_input = json!({"command": arg("CommandLine")});
        }
        "view_file" | "read_file" => {
            tool_name = json!("Read");
            tool_input = json!({"file_path": first_truthy(&args, &["AbsolutePath", "Path"], json!(""))});
        }
        "write_to_file" | "write_file" => {
            tool_name = json!("Write");
            tool_input = json!({
                "file_path": first_truthy(&args, &["TargetFile", "Path"], json!("")),
                "content": first_truthy(&args, &["CodeContent", "Content"], json!("")),
            });
        }
        "replace_file_content" | "edit_file" => {
            tool_name = json!("Edit");
            tool_input = json!({"file_path": first_truthy(&args, &["TargetFile", "Path"], json!(""))});
        }
        _ => {}
    }
    let ws = get_or(agy, "workspacePaths", json!([]));
    let cwd = match agy.get("cwd") {
        Some(v) if truthy(v) => v.clone(),
        _ => ws.get(0).cloned().unwrap_or_else(|| {
            json!(
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        }),
    };
    let sid = first_truthy(agy, &["session_id", "conversationId"], json!(""));
    let tpath = first_truthy(agy, &["transcript_path", "transcriptPath"], json!(""));
    json!({
        "session_id": sid,
        "conversationId": sid,
        "transcript_path": tpath,
        "transcriptPath": tpath,
        "cwd": cwd,
        "workspacePaths": ws,
        "tool_name": tool_name,
        "tool_input": tool_input,
        "stop_hook_active": agy.get("stop_hook_active").cloned().unwrap_or(json!(false)),
    })
}

/// Run `aodd-hooks <subcmd> <args>` (this binary) with `payload` on stdin; parsed stdout object, or None.
fn run_hook(subcmd: &str, payload: &Value, args: &[&str]) -> Option<Value> {
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe)
        .arg(subcmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let body = payload.to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(body.as_bytes());
    });
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(15) => {
                std::thread::sleep(Duration::from_millis(5))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let _ = writer.join();
    let out = reader.join().ok()?;
    serde_json::from_str::<Value>(out.trim()).ok().filter(Value::is_object)
}

/// Translate a Claude `dispatch PreToolUse` output into Antigravity's accepted shape.
/// Antigravity's protojson schema only accepts `decision` (and `reason` on deny);
/// advice-only `additionalContext` is dropped so agy never aborts on unknown fields.
pub fn pre_response(res: Option<&Value>) -> Value {
    let hso = res
        .and_then(|r| r.get("hookSpecificOutput"))
        .filter(|h| h.is_object());
    if let Some(h) = hso {
        if h.get("permissionDecision").and_then(Value::as_str) == Some("deny") {
            let reason = h
                .get("permissionDecisionReason")
                .cloned()
                .unwrap_or_else(|| json!("denied"));
            return json!({"decision": "deny", "reason": reason});
        }
    }
    json!({"decision": "allow"})
}

/// Translate a Claude `SessionStart` output into Antigravity's `injectSteps` shape.
pub fn start_response(res: Option<&Value>) -> Value {
    let ctx = res
        .and_then(|r| r.get("hookSpecificOutput"))
        .and_then(|h| h.get("additionalContext"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    match ctx {
        Some(c) => json!({"injectSteps": [{"systemMessage": {"systemMessage": c}}]}),
        None => json!({}),
    }
}

/// Extract `reason` from `memory project-memory stop` when `decision == "block"`.
pub fn stop_memory_note(res: Option<&Value>) -> Option<String> {
    let r = res?;
    if r.get("decision").and_then(Value::as_str) != Some("block") {
        return None;
    }
    r.get("reason")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn handle_start_with(
    agy: &Value,
    runner: impl Fn(&str, &Value, &[&str]) -> Option<Value>,
) -> Value {
    let cp = to_claude_payload(agy);
    let res = runner("memory", &cp, &["project-memory", "start", "--runtime", "antigravity"]);
    let board = crate::board_changes::check(&cp, "agy");
    let base_ctx = res
        .as_ref()
        .and_then(|r| r.get("hookSpecificOutput"))
        .and_then(|h| h.get("additionalContext"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let combined = match (base_ctx, board) {
        (Some(c), Some(b)) => Some(format!("{c}\n\n{b}")),
        (Some(c), None) => Some(c),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    match combined {
        Some(c) => json!({"injectSteps": [{"systemMessage": {"systemMessage": c}}]}),
        None => json!({}),
    }
}

pub fn handle_start(agy: &Value) -> Value {
    handle_start_with(agy, run_hook)
}

fn handle_pre_with(
    agy: &Value,
    runner: impl Fn(&str, &Value, &[&str]) -> Option<Value>,
) -> Value {
    let cp = to_claude_payload(agy);
    // Backup snapshot at the first tool call when SessionStart did not run (fail-open, never blocks).
    let _ = runner("memory", &cp, &["project-memory", "start", "--runtime", "antigravity"]);
    let res = runner("dispatch", &cp, &["PreToolUse"]);
    pre_response(res.as_ref())
}

pub fn handle_pre(agy: &Value) -> Value {
    handle_pre_with(agy, run_hook)
}

pub fn handle_post(agy: &Value) -> Value {
    run_hook("dispatch", &to_claude_payload(agy), &["PostToolUse"]);
    json!({})
}

/// (tool call count, skill file written, learning signals, skills loaded in order)
pub fn scan_transcript(transcript: &Path) -> (usize, bool, Vec<String>, Vec<String>) {
    let mut n = 0usize;
    let (mut corrections, mut fixes) = (0usize, 0usize);
    let mut written = false;
    let mut loaded: Vec<String> = Vec::new();
    let mut load = |sk: &str| {
        if !loaded.iter().any(|x| x == sk) {
            loaded.push(sk.to_string());
        }
    };
    let skill_files =
        |fp: &str| SKILL_FILE_RE.is_match(fp).unwrap_or(false) || fp.contains("agy-proposal");
    let fix = |c: &str| FIX_COMMIT_RE.is_match(c).unwrap_or(false);
    let bash_write = |c: &str| SKILL_BASH_WRITE_RE.is_match(c).unwrap_or(false);
    let md_skills = |t: &str| -> Vec<String> {
        SKILL_MD_RE
            .captures_iter(t)
            .filter_map(|c| c.ok())
            .filter_map(|c| c.get(2).map(|m| m.as_str().to_string()))
            .collect()
    };

    let Ok(bytes) = fs::read(transcript) else {
        return (0, false, Vec::new(), Vec::new());
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(rec) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if !rec.is_object() {
            continue;
        }
        let rtype = rec.get("type").and_then(Value::as_str);
        if matches!(rtype, Some("USER_INPUT" | "user"))
            || rec.get("source").and_then(Value::as_str) == Some("USER_EXPLICIT")
        {
            let msg_content = rec.get("message").and_then(|m| m.get("content"));
            let said = match (rec.get("content"), msg_content) {
                (Some(Value::String(s)), _) => s.clone(),
                (_, Some(c @ (Value::String(_) | Value::Array(_)))) => extract_text(c),
                _ => String::new(),
            };
            if !said.contains("[skill-capture]")
                && CORRECTION_RE.is_match(first_n_chars(&said, 400)).unwrap_or(false)
            {
                corrections += 1;
            }
        }

        let blocks = rec.get("message").and_then(|m| m.get("content")).and_then(Value::as_array);
        for b in blocks.into_iter().flatten() {
            if b.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            n += 1;
            let name = b.get("name").and_then(Value::as_str).unwrap_or("");
            let inp = get_or(b, "input", json!({}));
            let path = inp.get("file_path").and_then(Value::as_str).unwrap_or("");
            let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
            if name == "Skill" {
                if let Some(sk) = inp.get("skill").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    load(sk.rsplit(':').next().unwrap_or(sk));
                }
            }
            let scan_txt = match name {
                "Read" => path,
                "Bash" => cmd,
                _ => "",
            };
            md_skills(scan_txt).iter().for_each(|s| load(s));
            if matches!(name, "Write" | "Edit" | "MultiEdit") {
                written |= skill_files(path);
            } else if name == "Bash" {
                fixes += fix(cmd) as usize;
                written |= bash_write(cmd);
            }
        }

        for tc in rec.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
            if !tc.is_object() {
                continue;
            }
            n += 1;
            let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
            let args = get_or(tc, "args", json!({}));
            let fp = first_str(&args, &["TargetFile", "AbsolutePath", "Path", "file_path"]);
            let cmd = first_str(&args, &["CommandLine", "command"]);
            if name == "Skill" {
                if let Some(sk) = args.get("skill").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    load(sk.rsplit(':').next().unwrap_or(sk));
                }
            }
            for t in [&fp, &cmd] {
                md_skills(t).iter().for_each(|s| load(s));
            }
            if EDIT_TOOLS.contains(&name) {
                if !fp.is_empty() {
                    written |= skill_files(&fp);
                }
            } else if matches!(name, "run_command" | "Bash") {
                fixes += fix(&cmd) as usize;
                written |= bash_write(&cmd);
            }
        }
    }

    let mut signals = Vec::new();
    if corrections > 0 {
        signals.push(format!("{corrections} user correction(s)"));
    }
    if fixes > 0 {
        signals.push("fix commit".to_string());
    }
    (n, written, signals, loaded)
}

/// Note for the user (once per session) when the session had a learning signal. Err = a state write failed.
fn decide_skill_capture(cp: &Value) -> Result<Option<String>, ()> {
    let stop_active = cp.get("stop_hook_active").is_some_and(truthy);
    if std::env::var("CLAUDE_SKILL_CAPTURE").as_deref() == Ok("0") || stop_active {
        return Ok(None);
    }
    let sid = cp.get("session_id").and_then(Value::as_str).unwrap_or("");
    let transcript = Path::new(cp.get("transcript_path").and_then(Value::as_str).unwrap_or(""));
    if sid.is_empty() || !transcript.is_file() {
        return Ok(None);
    }
    let state_dir = paths::state().join("skill-capture");
    let marker = state_dir.join(sid);
    if marker.exists() {
        return Ok(None);
    }
    let (n, written, signals, loaded) = scan_transcript(transcript);
    if n < MIN_TOOL_CALLS || written || signals.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(&state_dir).map_err(|_| ())?;
    fs::write(&marker, n.to_string()).map_err(|_| ())?;
    let loaded_txt = if loaded.is_empty() {
        String::new()
    } else {
        format!(" Skills loaded: {}.", loaded.join(", "))
    };
    Ok(Some(format!(
        "[skill-capture] learning signal this session ({}; {n} tool calls): a skill patch may be worth it (for the central agent home, an agy-proposal), see {DOC}.{loaded_txt}",
        signals.join(", ")
    )))
}

fn handle_stop_with(
    agy: &Value,
    runner: impl Fn(&str, &Value, &[&str]) -> Option<Value>,
) -> Value {
    let mut notes: Vec<String> = Vec::new();
    let cp = to_claude_payload(agy);
    let mut step = || -> Result<(), ()> {
        if let Some(m) = runner("done-gate", &cp, &[])
            .and_then(|r| r.get("systemMessage").cloned())
            .filter(truthy)
        {
            notes.push(m.as_str().map(str::to_string).unwrap_or_else(|| m.to_string()));
        }
        if let Some(n) = decide_skill_capture(&cp)? {
            notes.push(n);
        }
        if !cp.get("stop_hook_active").is_some_and(truthy) {
            let res = runner("memory", &cp, &["project-memory", "stop", "--runtime", "antigravity"]);
            if let Some(reason) = stop_memory_note(res.as_ref()) {
                notes.push(reason);
            }
            if let Some(board) = crate::board_changes::check(&cp, "agy") {
                notes.push(board);
            }
        }
        runner("code-search-guard", &cp, &["stop"]);
        runner("work-log", &cp, &[]);
        Ok(())
    };
    let _ = step();
    notes.retain(|n| !n.is_empty());
    if notes.is_empty() {
        json!({"decision": "allow"})
    } else {
        json!({"decision": "allow", "systemMessage": notes.join("\n")})
    }
}

pub fn handle_stop(agy: &Value) -> Value {
    handle_stop_with(agy, run_hook)
}

pub fn run(args: &[String]) {
    let event = args.first().map(|s| s.to_lowercase()).unwrap_or_else(|| "pre".into());
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let data =
        serde_json::from_str::<Value>(raw.trim()).unwrap_or_else(|_| Value::Object(Map::new()));
    let ok = data.is_object(); // a non-object payload fails open, as the Python adapter did
    let out = if event.contains("start") {
        if ok { handle_start(&data) } else { json!({}) }
    } else if event.contains("pre") {
        if ok { handle_pre(&data) } else { json!({"decision": "allow"}) }
    } else if event.contains("post") {
        if ok { handle_post(&data) } else { json!({}) }
    } else if event.contains("stop") {
        if ok { handle_stop(&data) } else { json!({"decision": "allow"}) }
    } else {
        json!({"decision": "allow"})
    };
    println!("{out}");
}

#[cfg(test)]
mod tests {
    use super::{
        handle_pre_with, handle_start_with, handle_stop_with, start_response, stop_memory_note,
        to_claude_payload,
    };
    use serde_json::{Value, json};
    use std::cell::RefCell;

    #[test]
    fn maps_agy_cli_file_tools() {
        let r = to_claude_payload(&json!({
            "toolCall": {"name": "read_file", "args": {"Path": "/tmp/a.txt"}}
        }));
        assert_eq!(r["tool_name"], "Read");
        assert_eq!(r["tool_input"]["file_path"], "/tmp/a.txt");

        let w = to_claude_payload(&json!({
            "toolCall": {"name": "write_file", "args": {"Path": "/tmp/b.txt", "Content": "hi"}}
        }));
        assert_eq!(w["tool_name"], "Write");
        assert_eq!(w["tool_input"]["file_path"], "/tmp/b.txt");
        assert_eq!(w["tool_input"]["content"], "hi");

        let e = to_claude_payload(&json!({
            "toolCall": {"name": "edit_file", "args": {"Path": "/tmp/c.txt"}}
        }));
        assert_eq!(e["tool_name"], "Edit");
        assert_eq!(e["tool_input"]["file_path"], "/tmp/c.txt");
    }

    #[test]
    fn start_translates_context_or_empty() {
        let calls: RefCell<Vec<(String, Vec<String>, Value)>> = RefCell::new(Vec::new());
        let out = handle_start_with(
            &json!({"conversationId": "c-start", "workspacePaths": ["/tmp/proj"]}),
            |sub, cp, args| {
                calls.borrow_mut().push((
                    sub.to_string(),
                    args.iter().map(|s| (*s).to_string()).collect(),
                    cp.clone(),
                ));
                Some(json!({
                    "hookSpecificOutput": {
                        "hookEventName": "SessionStart",
                        "additionalContext": "project index"
                    }
                }))
            },
        );
        assert_eq!(
            out,
            json!({"injectSteps": [{"systemMessage": {"systemMessage": "project index"}}]})
        );
        let calls = calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "memory");
        assert_eq!(calls[0].1, vec!["project-memory", "start", "--runtime", "antigravity"]);
        assert_eq!(calls[0].2["session_id"], "c-start");
        assert_eq!(calls[0].2["cwd"], "/tmp/proj");

        assert_eq!(
            start_response(Some(&json!({"hookSpecificOutput": {"additionalContext": ""}}))),
            json!({})
        );
        assert_eq!(start_response(None), json!({}));
    }

    #[test]
    fn pre_runs_backup_project_memory_start_and_never_blocks() {
        let calls: RefCell<Vec<(String, Vec<String>)>> = RefCell::new(Vec::new());
        let out = handle_pre_with(
            &json!({
                "conversationId": "c-pre",
                "workspacePaths": ["/tmp/proj"],
                "toolCall": {"name": "run_command", "args": {"CommandLine": "ls"}}
            }),
            |sub, _cp, args| {
                calls.borrow_mut().push((
                    sub.to_string(),
                    args.iter().map(|s| (*s).to_string()).collect(),
                ));
                if sub == "memory" {
                    // Even if memory returns a non-allow payload or fails, pre must never block from it.
                    Some(json!({"hookSpecificOutput": {"permissionDecision": "deny", "additionalContext": "idx"}}))
                } else {
                    Some(json!({"hookSpecificOutput": {"hookEventName": "PreToolUse"}}))
                }
            },
        );
        assert_eq!(out, json!({"decision": "allow"}));
        let calls = calls.borrow();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, "memory");
        assert_eq!(calls[0].1, vec!["project-memory", "start", "--runtime", "antigravity"]);
        assert_eq!(calls[1].0, "dispatch");
        assert_eq!(calls[1].1, vec!["PreToolUse"]);

        // If memory fails (None), dispatch deny still takes effect.
        let out_deny = handle_pre_with(&json!({"conversationId": "c-pre2"}), |sub, _cp, _args| {
            if sub == "memory" {
                None
            } else {
                Some(json!({"hookSpecificOutput": {"permissionDecision": "deny", "permissionDecisionReason": "nope"}}))
            }
        });
        assert_eq!(out_deny, json!({"decision": "deny", "reason": "nope"}));
    }

    #[test]
    fn stop_runs_project_memory_unless_stop_hook_active() {
        let calls: RefCell<Vec<(String, Vec<String>)>> = RefCell::new(Vec::new());
        let out = handle_stop_with(
            &json!({"conversationId": "c-stop", "workspacePaths": ["/tmp/proj"], "stop_hook_active": false}),
            |sub, _cp, args| {
                calls.borrow_mut().push((
                    sub.to_string(),
                    args.iter().map(|s| (*s).to_string()).collect(),
                ));
                if sub == "memory" {
                    Some(json!({"decision": "block", "reason": "[project-memory] record note"}))
                } else {
                    None
                }
            },
        );
        assert_eq!(
            out,
            json!({"decision": "allow", "systemMessage": "[project-memory] record note"})
        );
        assert!(calls.borrow().iter().any(|(s, a)| {
            s == "memory" && a == &vec!["project-memory", "stop", "--runtime", "antigravity"]
        }));

        // stop_hook_active == true skips memory project-memory stop completely.
        let calls_active: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let out_active = handle_stop_with(
            &json!({"conversationId": "c-stop2", "stop_hook_active": true}),
            |sub, _cp, _args| {
                calls_active.borrow_mut().push(sub.to_string());
                Some(json!({"decision": "block", "reason": "should not run"}))
            },
        );
        assert_eq!(out_active, json!({"decision": "allow"}));
        assert!(!calls_active.borrow().iter().any(|s| s == "memory"));

        assert_eq!(
            stop_memory_note(Some(&json!({"decision": "allow", "reason": "ignored"}))),
            None
        );
        assert_eq!(
            stop_memory_note(Some(&json!({"decision": "block", "reason": ""}))),
            None
        );
    }
}
