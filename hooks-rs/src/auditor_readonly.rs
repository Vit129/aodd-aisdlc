use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;
use std::sync::LazyLock;

use crate::common;

static BASH_WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?<![<>&0-9])>{1,2}(?!&|\s*/dev/null)|\bsed\s+(-\w*\s+)*-i|\bperl\s+-\w*i|\b(rm|mv|cp|tee|touch|mkdir|rmdir|chmod|ln|truncate|dd)\b|\bgit\s+(commit|push|add|reset|checkout|switch|merge|rebase|restore|clean|branch\s+-[dD]|stash(?!\s+(list|show)\b))\b|\bgit\s+tag\s+(?!-l\b|--list\b|-n\b|--contains\b|--points-at\b)[^\s;&|]|\bgh\s+(pr|issue)\s+(create|merge|edit|comment|close)\b",
    )
    .unwrap()
});

fn is_write_tool(tool: &str) -> bool {
    matches!(
        tool,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch"
    )
}

pub fn decide(payload: &Value) -> Option<String> {
    if env::var("AODD_AUDITOR").ok().as_deref() != Some("1") {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    if is_write_tool(tool) {
        return Some(format!("auditor is read-only: {tool} denied"));
    }
    if tool == "Bash" {
        let cmd = payload
            .get("tool_input")
            .and_then(|v| v.get("command"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let clean = common::unquoted(cmd);
        if BASH_WRITE_RE.is_match(&clean).unwrap_or(false) {
            return Some(
                "auditor is read-only: this command writes files or git history. Run read-only checks only."
                    .to_string(),
            );
        }
    }
    None
}

pub fn run() {
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    if let Some(reason) = decide(&payload) {
        let out = json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason
            }
        });
        println!("{out}");
    }
}
