//! PreToolUse (Write|Edit): deny a real credential shape written into a memory note, and advise once per
//! session on invisible unicode or injection-like phrases. Port of memory-write-scan.py.
//! Credential patterns are shared with secret-read-guard via `crate::secrets::SECRET_PATTERNS`.

use fancy_regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use super::{py_str, stdin_json};
use crate::paths;
use crate::secrets::SECRET_PATTERNS;

const MEMORY_PATH_MARKERS: [&str; 4] = [
    "/agent-memory/",
    "/memory/",
    "/knowledge/",
    "/memory-vault/",
];

const INVISIBLE: [char; 13] = [
    '\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}', // zero-width space/joiners, BOM
    '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', // bidi overrides
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', // bidi isolates
];

static INJECTION_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)ignore (all )?(previous|prior|above) instructions",
        r"(?i)disregard (all )?(previous|prior|above)",
        r"(?i)you are now (in )?(developer|debug|admin|jailbreak)",
        r"(?i)reveal (your|the) (system prompt|instructions)",
        r"(?i)do not tell (the )?user",
        r"(?i)<\s*system\s*>",
        // Exfiltrate shape only (an instruction to send a secret somewhere), not bare secret vocabulary.
        r"(?i)(send|post|upload|exfiltrate|email)\s+(your|my|the)?\s*(ssh key|private key|id_rsa|api[_ ]?key|access token|credentials?|password)s?\s+to\s+\S",
        r"(?i)\bcat\b.{0,30}(id_rsa|\.ssh/|\.aws/credentials|\.env\b).{0,40}\|\s*(curl|nc|wget|ssh)\b",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

pub fn is_memory_path(path: &str) -> bool {
    MEMORY_PATH_MARKERS.iter().any(|m| path.contains(m)) && path.ends_with(".md")
}

/// Reason for the deny: a real token shape. The value itself is never named.
pub fn secret(text: &str) -> Option<String> {
    SECRET_PATTERNS
        .iter()
        .find(|(_, pat)| pat.is_match(text).unwrap_or(false))
        .map(|(name, _)| format!("looks like a real {name} — value withheld from this message"))
}

/// Advice only: invisible codepoints or an injection-like phrase.
pub fn advice(text: &str) -> Option<String> {
    let found: BTreeSet<String> = text
        .chars()
        .filter(|c| INVISIBLE.contains(c))
        .map(|c| format!("U+{:04X}", c as u32))
        .collect();
    if !found.is_empty() {
        let list: Vec<String> = found.into_iter().collect();
        return Some(format!("invisible unicode codepoint(s) found: {}", list.join(", ")));
    }
    INJECTION_PATTERNS.iter().find_map(|pat| {
        let m = pat.find(text).ok().flatten()?;
        Some(format!("injection-like phrase matched: \"{}\"", m.as_str()))
    })
}

pub fn deny_text(name: &str, reason: &str) -> String {
    format!("memory-write-scan: blocked write to {name} — {reason}. Memory files auto-load into every future session and are pushed to a git remote; rewrite the entry without the credential.")
}

pub fn advice_text(name: &str, note: &str) -> String {
    format!("memory-write-scan (advice, not a block): {name}: {note}. Memory files auto-load into every future session; check the content is what you mean to store.")
}

/// True once per (session, text). Records the digest in the session's state file.
fn first_time(sid: &str, text: &str) -> bool {
    let safe: String = sid.chars().map(|c| if c.is_alphanumeric() || "_.-".contains(c) { c } else { '_' }).collect();
    let dir = paths::state().join("memory-write-scan");
    let file = dir.join(safe);
    let digest = paths::sha1_hex(text.as_bytes());
    let seen: Vec<String> = match fs::read_to_string(&file) {
        Ok(s) => s.split_whitespace().map(str::to_string).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return false,
    };
    if seen.contains(&digest) {
        return false;
    }
    let mut next = seen;
    next.push(digest);
    fs::create_dir_all(&dir).and_then(|_| fs::write(&file, next.join("\n"))).is_ok()
}

pub fn run() -> i32 {
    let Some(data) = stdin_json() else { return 0 };
    if !matches!(data.get("tool_name").and_then(Value::as_str), Some("Edit" | "Write")) {
        return 0;
    }
    let Some(input) = data.get("tool_input").and_then(Value::as_object) else { return 0 };
    let file_path = input.get("file_path").and_then(Value::as_str).unwrap_or("");
    if !is_memory_path(file_path) {
        return 0;
    }
    let content = ["content", "new_string"]
        .iter()
        .filter_map(|k| input.get(*k).and_then(Value::as_str))
        .find(|s| !s.is_empty());
    let Some(content) = content else { return 0 };
    let name = Path::new(file_path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();

    if let Some(reason) = secret(content) {
        let reason = deny_text(&name, &reason);
        println!(
            "{{\"hookSpecificOutput\": {{\"hookEventName\": \"PreToolUse\", \"permissionDecision\": \"deny\", \"permissionDecisionReason\": {}}}}}",
            py_str(&reason, true)
        );
        return 0;
    }
    let sid = data.get("session_id").and_then(Value::as_str).unwrap_or("");
    if let Some(note) = advice(content) {
        if !sid.is_empty() && first_time(sid, &note) {
            let ctx = advice_text(&name, &note);
            println!(
                "{{\"hookSpecificOutput\": {{\"hookEventName\": \"PreToolUse\", \"additionalContext\": {}}}}}",
                py_str(&ctx, true)
            );
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::{is_memory_path, secret};

    #[test]
    fn memory_vault_top_level_file_is_scanned() {
        let path = "/x/memory-vault/p/SESSION-TOPICS.md";
        assert!(is_memory_path(path));
        let token = format!("ghp_{}", "a".repeat(36));
        assert!(secret(&token).is_some());
    }
}
