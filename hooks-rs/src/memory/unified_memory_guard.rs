//! PreToolUse (Write|Edit): per-project agent-memory lives only in the central vault. Writing to
//! `<Personal>/<proj>/agent-memory/...` or to the curated items of `~/.<tool>/agent-memory/` would silently
//! re-create a second copy, so it is denied with the central path. Port of unified-memory-guard.py.
//! Inert unless the vault layout exists (see `vault::enabled`). Fails open. Bash writes are not seen.

use serde_json::Value;
use std::path::Path;

use super::vault;

/// The deny reason, or None.
pub fn decide(payload: &Value) -> Option<String> {
    if !vault::enabled() {
        return None;
    }
    let fp = payload.get("tool_input")?.get("file_path")?.as_str().filter(|s| !s.is_empty())?;
    let fp = Path::new(fp);
    let central = vault::central()?;
    let target = if let Some((proj, rel)) = vault::personal_project_of(fp) {
        central.join(proj).join(rel)
    } else {
        let rel = vault::curated_local_rel(fp)?;
        central.join(vault::workspace_of(fp)).join(rel)
    };
    Some(format!(
        "unified-memory-guard: per-project memory lives only in the shared memory vault. Write to {} instead (clone if missing: {}).",
        target.display(),
        vault::clone_hint()
    ))
}

pub fn run() -> i32 {
    if let Some(reason) = super::stdin_json().as_ref().and_then(decide) {
        println!(
            "{}",
            serde_json::json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason
            }})
        );
    }
    0
}
