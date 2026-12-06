use serde_json::{Value, json};

use crate::{
    auditor_readonly, board_changes, code_search_guard, coding_rules_gate, common,
    delegation_nudge, dirty_branch_switch_guard, done_gate, memory, paths, secret_read_guard,
    skill_capture_nudge, subagent_rules, work_log,
};

fn deny(reason: &str) {
    println!(
        "{}",
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason
            }
        })
    );
}

fn dispatch_pre(payload: &Value) {
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let mut contexts = Vec::new();

    if matches!(
        tool,
        "Bash" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch"
    ) {
        if let Some(reason) = auditor_readonly::decide(payload) {
            println!(
                "{}",
                json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": reason
                    }
                })
            );
            return;
        }
    }

    if matches!(tool, "Agent" | "Task") {
        if let Some(reason) = delegation_nudge::decide_ops_model(payload) {
            deny(&reason);
            return;
        }
    }

    if matches!(tool, "Write" | "Edit") {
        if let Some(reason) = memory::unified_memory_guard::decide(payload) {
            deny(&reason);
            return;
        }
    }

    if matches!(tool, "Read" | "Bash" | "Edit" | "Write" | "MultiEdit") {
        if let Some(out) = secret_read_guard::decide(payload) {
            if let Some(hso) = out.get("hookSpecificOutput") {
                if hso.get("permissionDecision").and_then(Value::as_str) == Some("deny") {
                    println!("{out}");
                    return;
                }
                if let Some(ctx) = hso.get("additionalContext").and_then(Value::as_str) {
                    contexts.push(ctx.to_string());
                }
            }
        }
    }

    if matches!(
        tool,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "Bash"
    ) {
        if let Some(out) = coding_rules_gate::decide_pre(payload) {
            if let Some(ctx) = out
                .get("hookSpecificOutput")
                .and_then(|h| h.get("additionalContext"))
                .and_then(Value::as_str)
            {
                contexts.push(ctx.to_string());
            }
        }
    }

    if tool == "Bash" {
        if let Some(ctx) = dirty_branch_switch_guard::run_payload(payload) {
            contexts.push(ctx);
        }
    }

    if matches!(tool, "Bash" | "Grep" | "Read" | "Glob") {
        if let Some(out) = code_search_guard::decide_pre(payload) {
            if let Some(ctx) = out
                .get("hookSpecificOutput")
                .and_then(|h| h.get("additionalContext"))
                .and_then(Value::as_str)
            {
                contexts.push(ctx.to_string());
            }
        }
    }

    if !contexts.is_empty() {
        println!(
            "{}",
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "additionalContext": contexts.join("\n")
                }
            })
        );
    }
}

fn dispatch_post(payload: &Value) {
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let mut contexts = Vec::new();

    if matches!(tool, "Read" | "Bash") {
        coding_rules_gate::record_post(payload);
    }

    if tool == "Bash"
        || (tool.starts_with("mcp__") && tool.ends_with("__project_search"))
        || tool == "project_search"
    {
        code_search_guard::record_post(payload);
    }

    if tool == "Bash" {
        if let Some(note) = skill_capture_nudge::post_tool(payload) {
            contexts.push(note.to_string());
        }
    }

    if matches!(
        tool,
        "Read"
            | "Grep"
            | "Glob"
            | "Bash"
            | "Agent"
            | "Task"
            | "exec"
            | "spawn_agent"
            | "followup_task"
    ) {
        if let Some(msg) = delegation_nudge::decide(payload) {
            contexts.push(msg);
        }
    }

    if !contexts.is_empty() {
        println!(
            "{}",
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PostToolUse",
                    "additionalContext": contexts.join("\n")
                }
            })
        );
    }
}

fn dispatch_stop(payload: &Value) {
    let mut msgs = Vec::new();
    if let Some(v) = code_search_guard::decide_stop(payload) {
        if let Some(m) = v.get("systemMessage").and_then(Value::as_str) {
            msgs.push(m.to_string());
        }
    }
    if let Some(m) = skill_capture_nudge::decide(payload) {
        msgs.push(m);
    }
    if let Some(m) = done_gate::decide(payload, &paths::reports()) {
        msgs.push(m);
    }
    work_log::record(payload);

    if !msgs.is_empty() {
        println!("{}", json!({"systemMessage": msgs.join("\n\n")}));
    }
}

pub fn run(args: &[String]) {
    let event = args.first().map(String::as_str).unwrap_or("");
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    match event {
        "PreToolUse" | "pre" => dispatch_pre(&payload),
        "PostToolUse" | "post" => dispatch_post(&payload),
        "Stop" | "stop" => dispatch_stop(&payload),
        "SessionStart" | "start" => {
            let mut parts = Vec::new();
            if let Some(ctx) = memory::project_memory::start_context(&payload, "claude") {
                parts.push(ctx);
            }
            if let Some(board) = board_changes::check(&payload, "claude") {
                parts.push(board);
            }
            if !parts.is_empty() {
                println!(
                    "{}",
                    json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": parts.join("\n\n")}})
                );
            }
        }
        "SubagentStart" | "subagent" => {
            if let Some(out) = subagent_rules::decide(&payload) {
                println!("{out}");
            }
        }
        _ => {}
    }
}
