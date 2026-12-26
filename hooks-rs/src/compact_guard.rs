use serde_json::{Value, json};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::{common, paths};

const DEFAULT_THRESHOLD: u64 = 400_000;
const TAIL_BYTES: u64 = 128 * 1024;

fn threshold() -> u64 {
    match env::var("AODD_COMPACT_WARN_TOKENS") {
        Ok(raw) => raw.trim().parse::<u64>().unwrap_or(DEFAULT_THRESHOLD),
        Err(_) => DEFAULT_THRESHOLD,
    }
}

fn state_path(sid: &str) -> PathBuf {
    paths::state().join(format!("compact-guard-{}.json", paths::sanitize_id(sid)))
}

fn read_state(path: &Path) -> (bool, u64) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (false, 0);
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return (false, 0);
    };
    let warned = v.get("warned").and_then(Value::as_bool).unwrap_or(false);
    let last_ctx = v.get("last_ctx").and_then(Value::as_u64).unwrap_or(0);
    (warned, last_ctx)
}

fn write_state(path: &Path, warned: bool, last_ctx: u64) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let body = json!({ "warned": warned, "last_ctx": last_ctx }).to_string();
    let _ = fs::write(path, body);
}

fn latest_context_tokens(transcript_path: &Path) -> Option<u64> {
    let mut f = File::open(transcript_path).ok()?;
    let len = f.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    let start = len.saturating_sub(TAIL_BYTES);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);

    for line in text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(usage) = v.pointer("/message/usage").and_then(Value::as_object) else {
            continue;
        };
        let input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache_create = usage
            .get("cache_creation_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cache_read = usage
            .get("cache_read_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        return Some(input.saturating_add(cache_create).saturating_add(cache_read));
    }
    None
}

pub fn decide(payload: &Value) -> Option<String> {
    let thresh = threshold();
    if thresh == 0 {
        return None;
    }
    let sid = payload.get("session_id").and_then(Value::as_str)?;
    if sid.is_empty() {
        return None;
    }
    let transcript = payload.get("transcript_path").and_then(Value::as_str)?;
    if transcript.is_empty() {
        return None;
    }
    let ctx = latest_context_tokens(Path::new(transcript))?;

    let sp = state_path(sid);
    let (mut warned, _last_ctx) = read_state(&sp);

    if ctx < thresh / 2 {
        warned = false;
        write_state(&sp, warned, ctx);
        return None;
    }

    if ctx >= thresh && !warned {
        write_state(&sp, true, ctx);
        return Some(format!(
            "compact-guard (advice, not a block): current context is ~{ctx} tokens (threshold {thresh}). Before suggesting `/compact`, read `rules/compact.md` and record settled decisions, state, and next steps to `.md`."
        ));
    }

    write_state(&sp, warned, ctx);
    None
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
