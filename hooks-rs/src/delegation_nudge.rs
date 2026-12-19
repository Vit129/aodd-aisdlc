use serde_json::{Value, json};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::{common, models, paths};

const MAX_BYTES: usize = 40_000;
const MAX_LINES: usize = 300;
const STREAK: u64 = 8;

fn is_lookup(tool: &str) -> bool {
    matches!(tool, "Read" | "Grep" | "Glob" | "Bash" | "exec")
}

fn is_delegate(tool: &str) -> bool {
    matches!(tool, "Agent" | "Task" | "spawn_agent" | "followup_task")
}

fn codex_meta(transcript: Option<&str>) -> (bool, bool) {
    let Some(t) = transcript else {
        return (false, false);
    };
    let base = Path::new(t)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !base.contains("rollout-") {
        return (false, false);
    }
    let Ok(f) = File::open(t) else {
        return (true, false);
    };
    let mut line = String::new();
    let mut reader = BufReader::new(f);
    if reader.read_line(&mut line).is_err() {
        return (true, false);
    }
    let Ok(v) = serde_json::from_str::<Value>(&line) else {
        return (true, false);
    };
    let is_sub = v
        .get("payload")
        .and_then(|p| p.get("source"))
        .and_then(Value::as_object)
        .is_some_and(|m| m.contains_key("subagent"));
    (true, is_sub)
}

fn response_size(resp: &Value) -> (usize, usize) {
    let text = match resp.as_str() {
        Some(s) => s.to_string(),
        None => serde_json::to_string(resp).unwrap_or_default(),
    };
    let nbytes = text.len();
    let real_nl = text.matches('\n').count();
    let esc_nl = text.matches("\\n").count();
    (nbytes, real_nl + esc_nl)
}

pub fn decide(payload: &Value) -> Option<String> {
    if env::var("AODD_DELEGATION_NUDGE").ok().as_deref() == Some("0") {
        return None;
    }
    if payload
        .get("agent_id")
        .is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
    {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str)?;
    let sid = payload.get("session_id").and_then(Value::as_str)?;
    if sid.is_empty() || (!is_lookup(tool) && !is_delegate(tool)) {
        return None;
    }
    let (codex, sub) = codex_meta(payload.get("transcript_path").and_then(Value::as_str));
    if sub {
        return None;
    }
    let dir = paths::state().join("delegation-nudge");
    let file = dir.join(paths::sanitize_id(sid));
    let st: Value = fs::read_to_string(&file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));

    let calls = st.get("calls").and_then(Value::as_u64).unwrap_or(0) + 1;
    let mut streak = st.get("streak").and_then(Value::as_u64).unwrap_or(0);
    let mut nudged = st.get("nudged").and_then(Value::as_bool).unwrap_or(false)
        || st
            .get("streak_nudged")
            .and_then(Value::as_bool)
            .unwrap_or(false);

    let mut why: Option<String> = None;
    if is_delegate(tool) {
        streak = 0;
    } else {
        streak += 1;
        let resp = payload
            .get("tool_response")
            .cloned()
            .unwrap_or(Value::String(String::new()));
        let (nbytes, nlines) = response_size(&resp);
        if nbytes > MAX_BYTES || nlines > MAX_LINES {
            why = Some(format!(
                "{tool} returned a large output ({} KB, {nlines} lines) into the main context",
                nbytes / 1000
            ));
        } else if streak >= STREAK {
            why = Some(format!(
                "{streak} lookups in a row in the main session without delegating"
            ));
        }
    }

    if nudged {
        why = None;
    }
    if why.is_some() {
        streak = 0;
        nudged = true;
    }

    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(
        &file,
        json!({"calls": calls, "streak": streak, "nudged": nudged}).to_string(),
    );

    why.map(|w| {
        let tool = if codex { "codex" } else { "claude" };
        let tier = match (models::pick(tool, "read"), models::tier_model(tool, "middle"), models::tier_model(tool, "big")) {
            (Some(p), Some(mid), Some(big)) if codex => format!(
                "a {0} subagent (spawn_agent with model {0}; {mid} for code, {big} stays the main session), effort `{1}`",
                p.model, p.effort
            ),
            (Some(p), _, _) => format!("a {0} subagent (Agent model: \"{0}\"), effort `{1}`", p.model, p.effort),
            // policy unreadable: name only the tier and where the values live
            _ => "a small-tier subagent (model and effort: rules/effort/models.json)".to_string(),
        };
        format!(
            "[delegation-nudge] {w}. See rules/ai-sdlc/delegation.md: send the next search, file sweep, log read or test run to {tier}, returning paths and a short excerpt. Announce it once per plan (model, effort, number of runs) and wait for a yes. A lookup the main session does itself needs no announcement."
        )
    })
}

const OPS_MARKERS: [&str; 8] = [
    "git push",
    "git tag",
    "git commit",
    "gh pr create",
    "gh pr merge",
    "gh release",
    "npm run release",
    "release.sh",
];

fn ops_deny(small: &str, middle: &str) -> String {
    format!("git/release ops go to {small} (rules/ai-sdlc/git-ops.md). Split code work ({middle}) from ops ({small}), or add [model-override: user] when the user named the model.")
}

/// PreToolUse Agent/Task: a main-session subagent prompt that carries git/release ops must run on the small-tier model.
/// Returns the deny reason. Fails open (None) on anything unexpected, including an unreadable model policy.
pub fn decide_ops_model(payload: &Value) -> Option<String> {
    if payload
        .get("agent_id")
        .is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
    {
        return None;
    }
    if !matches!(payload.get("tool_name").and_then(Value::as_str)?, "Agent" | "Task") {
        return None;
    }
    let ti = payload.get("tool_input")?;
    let prompt = ti.get("prompt").and_then(Value::as_str)?;
    let model = ti.get("model").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let small = models::tier_model("claude", "small")?;
    if model.contains(&small.to_lowercase()) || prompt.contains("[model-override: user]") {
        return None;
    }
    let lower = prompt.to_lowercase();
    OPS_MARKERS
        .iter()
        .any(|m| lower.contains(m))
        .then(|| ops_deny(&small, &models::tier_model("claude", "middle").unwrap_or_else(|| "middle tier".into())))
}

pub fn run() {
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    if let Some(msg) = decide(&payload) {
        println!(
            "{}",
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PostToolUse",
                    "additionalContext": msg
                }
            })
        );
    }
}
