use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;

use crate::{common, paths};

const DIGEST: &str = "AODD rules for this subagent:
- Verify in full: read every file your answer depends on; never infer from a filename. Say \"not checked\" for the rest.
- Scope: every place the change must reach (callers, tests, fixtures, config); no extra features.
- Smallest complete change: reuse what exists, then stdlib. No wrapper or \"for later\" code.
- Fix what your change breaks. Never cut validation at trust boundaries, data-loss handling or security.
- A deliberate shortcut gets `shortcut: <the limit>, <when to upgrade>`.
- Close with a short note: anything skipped or unchecked, and any risk.";

pub fn decide(payload: &Value) -> Option<Value> {
    if env::var("SUBAGENT_RULES").ok().as_deref() == Some("0") {
        return None;
    }
    if let Ok(pat) = env::var("SUBAGENT_RULES_MATCH") {
        if !pat.is_empty() {
            if let Ok(re) = Regex::new(&format!("(?i){pat}")) {
                let agent_type = payload
                    .get("agent_type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !re.is_match(agent_type).unwrap_or(false) {
                    return None;
                }
            }
        }
    }
    let mut text = DIGEST.to_string();
    let rules = paths::claude_home().join("rules").join("coding.md");
    if rules.is_file() {
        text.push_str(&format!("\nBefore editing code, read {}.", rules.display()));
    }
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "SubagentStart",
            "additionalContext": text
        }
    }))
}

pub fn run() {
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    if let Some(out) = decide(&payload) {
        println!("{out}");
    }
}
