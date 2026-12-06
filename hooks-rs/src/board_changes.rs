//! Notify the AI when the human updates the project's board in `board-ui/`.
//! Reads `$AODD_STATE/board-events.jsonl` incrementally using a per-(runtime, project) byte cursor.
//! Fails open on any I/O or parse error.

use serde_json::Value;
use std::env;
use std::fs;
use std::path::PathBuf;

use crate::paths;

const MAX_SHOWN: usize = 8;

fn resolve_cwd(payload: &Value) -> PathBuf {
    if let Some(s) = payload.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        return paths::expand_tilde(s);
    }
    if let Some(s) = payload
        .get("workspacePaths")
        .and_then(|w| w.get(0))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return paths::expand_tilde(s);
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn format_val(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) if s.is_empty() => "\"\"".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "none".to_string(),
        Some(other) => other.to_string(),
    }
}

fn format_changes(changes: &[Value]) -> String {
    let mut parts = Vec::new();
    for ch in changes {
        let field = ch.get("field").and_then(Value::as_str).unwrap_or("");
        if field == "created" {
            let to = ch.get("to").unwrap_or(&Value::Null);
            let status = to.get("status").and_then(Value::as_str).unwrap_or("backlog");
            let priority = to.get("priority").and_then(Value::as_str).unwrap_or("");
            if priority.is_empty() {
                parts.push(format!("created (status={status})"));
            } else {
                parts.push(format!("created (status={status}, priority={priority})"));
            }
        } else if !field.is_empty() {
            let from = format_val(ch.get("from"));
            let to = format_val(ch.get("to"));
            parts.push(format!("{field} {from} -> {to}"));
        }
    }
    parts.join(", ")
}

pub fn check(payload: &Value, runtime: &str) -> Option<String> {
    if env::var("BOARD_CHANGE_HOOK").ok().as_deref() == Some("0") {
        return None;
    }
    let log = paths::state().join("board-events.jsonl");
    if !log.is_file() {
        return None;
    }
    let cwd = resolve_cwd(payload);
    let names = paths::project_names(Some(&cwd));
    if names.is_empty() {
        return None;
    }

    let bytes = fs::read(&log).ok()?;
    let file_len = bytes.len();
    let proj_key = paths::sanitize_id(&names[0]);
    let cursor_file = paths::state()
        .join("board-events-cursors")
        .join(format!("{runtime}-{proj_key}.offset"));

    let mut offset = fs::read_to_string(&cursor_file)
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if offset > file_len {
        offset = 0;
    }
    if offset == file_len {
        return None;
    }

    if let Some(parent) = cursor_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&cursor_file, file_len.to_string());

    let slice = String::from_utf8_lossy(&bytes[offset..]);
    let mut matched: Vec<(String, String, String, String)> = Vec::new();
    for line in slice.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(proj) = ev.get("project").and_then(Value::as_str) else {
            continue;
        };
        if !names.iter().any(|n| n == proj) {
            continue;
        }
        let feature = ev
            .get("feature")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let ts = ev.get("ts").and_then(Value::as_str).unwrap_or("").to_string();
        let summary = ev
            .get("changes")
            .and_then(Value::as_array)
            .map(|arr| format_changes(arr))
            .unwrap_or_default();
        if !summary.is_empty() {
            matched.push((proj.to_string(), feature, summary, ts));
        }
    }

    if matched.is_empty() {
        return None;
    }

    let proj_label = &matched[0].0;
    let total = matched.len();
    let mut lines = vec![format!(
        "[board-change] User updated board for {proj_label} ({total} event(s)):"
    )];
    for (_, feature, summary, ts) in matched.iter().take(MAX_SHOWN) {
        if ts.is_empty() {
            lines.push(format!("- {feature}: {summary}"));
        } else {
            lines.push(format!("- {feature}: {summary} ({ts})"));
        }
    }
    if total > MAX_SHOWN {
        lines.push(format!("... and {} more", total - MAX_SHOWN));
    }
    Some(lines.join("\n"))
}
