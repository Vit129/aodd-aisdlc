//! Learning signals in a Claude Code transcript (user corrections, fix commits, skill edits), read by the work log.
use fancy_regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::LazyLock;



pub(crate) static CORRECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)ไม่ใช่|ทำผิด|ผิดแล้ว|อย่าทำ|ไม่ต้องทำแบบ|ยาวไป|สั้นๆ|\b(no[,.]|wrong|that'?s not|too (long|verbose)|stop doing)\b")
        .unwrap()
});
pub(crate) static FIX_COMMIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)git commit[\s\S]{0,80}?\b(fix|revert)(\(|:)").unwrap()
});
pub(crate) static SKILL_FILE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[\s/'"])skills/[^/\s]+/(SKILL\.md|references/|scripts/|templates/)"#).unwrap()
});
pub(crate) static SKILL_BASH_WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?<![0-9&])>>?\s*['"]?\S*skills/[^/\s]+/|\b(sed\s+-i|tee|cp|mv|install)\b[^|;&]*skills/[^/\s]+/|open\([^)]*skills/[^)]*,\s*['"][wa]"#)
        .unwrap()
});
pub(crate) static SKILL_MD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(/[^\s'"$*?{}]*/skills/([A-Za-z0-9][\w.:-]*)/SKILL\.md)"#).unwrap()
});
static PATCH_FILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\*\*\* (?:Add|Update|Delete) File: (.+?)\s*$").unwrap());

pub(crate) fn extract_text(content: &Value) -> String {
    if let Some(s) = content.as_str() {
        return s.to_string();
    }
    let Some(arr) = content.as_array() else {
        return String::new();
    };
    arr.iter()
        .filter_map(|b| {
            if b.get("type").and_then(Value::as_str) == Some("text") {
                b.get("text").and_then(Value::as_str)
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn first_n_chars(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

pub fn scan(transcript: &Path, since: usize) -> (usize, bool, Vec<String>, Vec<String>) {
    let mut n = 0usize;
    let mut corrections = 0usize;
    let mut fixes = 0usize;
    let mut written = false;
    let mut loaded: HashMap<String, String> = HashMap::new();
    let mut loaded_order: Vec<String> = Vec::new();

    let Ok(f) = File::open(transcript) else {
        return (0, false, Vec::new(), Vec::new());
    };
    for line in BufReader::new(f).lines().map_while(Result::ok) {
        let Ok(rec) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(pl) = rec.get("payload").and_then(Value::as_object) {
            let ptype = pl.get("type").and_then(Value::as_str).unwrap_or("");
            if ptype == "message" && pl.get("role").and_then(Value::as_str) == Some("user") {
                let said = pl
                    .get("content")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|b| {
                                if b.get("type").and_then(Value::as_str) == Some("input_text") {
                                    b.get("text").and_then(Value::as_str)
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let said = said.trim();
                if n >= since
                    && !said.is_empty()
                    && !said.starts_with('<')
                    && !said.starts_with("# AGENTS.md")
                    && !said.contains("[skill-capture]")
                    && CORRECTION_RE
                        .is_match(first_n_chars(said, 400))
                        .unwrap_or(false)
                {
                    corrections += 1;
                }
            } else if matches!(ptype, "function_call" | "custom_tool_call") {
                n += 1;
                let name = pl.get("name").and_then(Value::as_str).unwrap_or("");
                if name == "exec_command" {
                    let args_s = pl.get("arguments").and_then(Value::as_str).unwrap_or("{}");
                    let cmd = serde_json::from_str::<Value>(args_s)
                        .ok()
                        .and_then(|v| v.get("cmd").and_then(Value::as_str).map(str::to_string))
                        .unwrap_or_default();
                    for caps in SKILL_MD_RE.captures_iter(&cmd).filter_map(|c| c.ok()) {
                        if let (Some(full), Some(sk)) = (caps.get(1), caps.get(2)) {
                            if !loaded.contains_key(sk.as_str()) {
                                loaded_order.push(sk.as_str().to_string());
                            }
                            loaded.insert(sk.as_str().to_string(), full.as_str().to_string());
                        }
                    }
                    if n > since {
                        if FIX_COMMIT_RE.is_match(&cmd).unwrap_or(false) {
                            fixes += 1;
                        }
                        if SKILL_BASH_WRITE_RE.is_match(&cmd).unwrap_or(false) {
                            written = true;
                        }
                    }
                } else if name == "apply_patch" && n > since {
                    let inp = pl.get("input").and_then(Value::as_str).unwrap_or("");
                    for caps in PATCH_FILE_RE.captures_iter(inp).filter_map(|c| c.ok()) {
                        if let Some(fp) = caps.get(1).map(|m| m.as_str()) {
                            if SKILL_FILE_RE.is_match(fp).unwrap_or(false) {
                                written = true;
                            }
                        }
                    }
                }
            }
            continue;
        }

        let content = rec
            .get("message")
            .and_then(|m| m.get("content"))
            .unwrap_or(&Value::Null);
        let said = extract_text(content);
        if rec.get("type").and_then(Value::as_str) == Some("user")
            && n >= since
            && !said.contains("[skill-capture]")
            && CORRECTION_RE
                .is_match(first_n_chars(&said, 400))
                .unwrap_or(false)
        {
            corrections += 1;
        }
        let Some(blocks) = content.as_array() else {
            continue;
        };
        for block in blocks {
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            n += 1;
            let name = block.get("name").and_then(Value::as_str).unwrap_or("");
            let inp = block.get("input").unwrap_or(&Value::Null);
            let path = inp.get("file_path").and_then(Value::as_str).unwrap_or("");
            let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
            if name == "Skill" {
                if let Some(sk) = inp.get("skill").and_then(Value::as_str) {
                    let short = sk.rsplit(':').next().unwrap_or(sk).to_string();
                    if !loaded.contains_key(&short) {
                        loaded_order.push(short.clone());
                        loaded.insert(short, String::new());
                    }
                }
            }
            let scan_txt = match name {
                "Read" => path,
                "Bash" => cmd,
                _ => "",
            };
            for caps in SKILL_MD_RE.captures_iter(scan_txt).filter_map(|c| c.ok()) {
                if let (Some(full), Some(sk)) = (caps.get(1), caps.get(2)) {
                    if !loaded.contains_key(sk.as_str()) {
                        loaded_order.push(sk.as_str().to_string());
                    }
                    loaded.insert(sk.as_str().to_string(), full.as_str().to_string());
                }
            }
            if n <= since {
                continue;
            }
            if matches!(name, "Write" | "Edit" | "MultiEdit")
                && SKILL_FILE_RE.is_match(path).unwrap_or(false)
            {
                written = true;
            } else if name == "Bash" {
                if FIX_COMMIT_RE.is_match(cmd).unwrap_or(false) {
                    fixes += 1;
                }
                if SKILL_BASH_WRITE_RE.is_match(cmd).unwrap_or(false) {
                    written = true;
                }
            }
        }
    }

    let mut signals = Vec::new();
    if corrections > 0 {
        signals.push(format!("{corrections} user correction(s)"));
    }
    if fixes > 0 {
        signals.push("fix commit".to_string());
    }
    (n, written, signals, loaded_order)
}
