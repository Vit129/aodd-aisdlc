use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;
use std::sync::LazyLock;

use crate::common;

static BASH_WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?<![<>&])\d*>{1,2}(?!&|\s*/dev/null)|\bsed\s+(-\w*\s+)*-i|\bperl\s+-\w*i|\b(rm|mv|cp|tee|touch|mkdir|rmdir|chmod|ln|truncate|dd)\b|\bgit\s+(-\S*(\s+[^\s;&|-]\S*)?\s+)*(commit|push|add|reset|checkout|switch|merge|rebase|restore|clean|branch\s+-[dD]|stash(?!\s+(list|show)\b))\b|\bgit\s+(-\S*(\s+[^\s;&|-]\S*)?\s+)*tag\s+(?!-l\b|--list\b|-n\b|--contains\b|--points-at\b)[^\s;&|]|\bgh\s+(pr|issue)\s+(create|merge|edit|comment|close)\b",
    )
    .unwrap()
});

// `sh -c '...'` (also after `--login`, `-o errexit`) hides its script inside quotes, which `unquoted` strips; check the raw text then.
static SHELL_C_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(sh|bash|zsh|dash)\s+(-[\w-]+(\s+[^\s-]\S*)?\s+)*-\w*c\b|\beval\b").unwrap());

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
        let hidden_script = SHELL_C_RE.is_match(&clean).unwrap_or(false);
        // shortcut: interpreters (`python -c`, `node -e`) can still write; a regex cannot police them,
        // so the auditor's permission settings are the real boundary there.
        if BASH_WRITE_RE.is_match(&clean).unwrap_or(false)
            || (hidden_script && BASH_WRITE_RE.is_match(cmd).unwrap_or(false))
        {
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
