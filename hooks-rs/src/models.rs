//! Reader for rules/effort/models.json, the one place default tiers, models and efforts live.
//! Every failure is `None`: callers fail open and name only the tier.

use serde_json::Value;
use std::env;
use std::fs;
use std::path::PathBuf;

use crate::paths;

pub struct Pick {
    pub model: String,
    pub effort: String,
}

/// Where the policy may be: $AODD_MODELS_FILE, then next to the installed binary (<home>/hooks/..), then the Claude home.
fn candidates() -> Vec<PathBuf> {
    let rel = ["rules", "effort", "models.json"];
    // tests read the repo's own file, never the developer's installed copy
    #[cfg(test)]
    if env::var("AODD_MODELS_FILE").is_err() {
        return vec![rel.iter().fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."), |a, s| a.join(s))];
    }
    let mut out = Vec::new();
    if let Some(p) = env::var("AODD_MODELS_FILE").ok().filter(|v| !v.is_empty()) {
        return vec![paths::expand_env_path(&p)];
    }
    if let Some(dir) = env::current_exe().ok().and_then(|e| e.parent().and_then(|d| d.parent()).map(PathBuf::from)) {
        out.push(rel.iter().fold(dir, |a, s| a.join(s)));
    }
    out.push(rel.iter().fold(paths::claude_home(), |a, s| a.join(s)));
    out
}

fn load() -> Option<Value> {
    candidates().iter().find_map(|p| {
        let v: Value = serde_json::from_str(&fs::read_to_string(p).ok()?).ok()?;
        (v.get("schema").and_then(Value::as_i64) == Some(1)).then_some(v)
    })
}

pub(crate) fn pick_from(policy: &Value, tool: &str, work: &str) -> Option<Pick> {
    let w = policy.get("work")?.get(work)?;
    let tier = w.get("tier")?.as_str()?;
    Some(Pick {
        model: policy.get("tools")?.get(tool)?.get(tier)?.as_str()?.to_string(),
        effort: w.get("effort")?.as_str()?.to_string(),
    })
}

/// Model and effort for a kind of work with one tool (`claude`, `codex`); None when the policy is unreadable.
pub fn pick(tool: &str, work: &str) -> Option<Pick> {
    pick_from(&load()?, tool, work)
}

/// The model of a tier for a tool (`big`, `middle`, `small`).
pub fn tier_model(tool: &str, tier: &str) -> Option<String> {
    load()?.get("tools")?.get(tool)?.get(tier)?.as_str().map(str::to_string)
}
