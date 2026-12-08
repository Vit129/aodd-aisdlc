use fancy_regex::Regex;
use glob::glob;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use crate::{common, paths, secrets};

const WORD_PAT: &str = r"(?:pats?|tokens?|api[_-]?keys?|secrets?|passw(?:or)?ds?|private[_-]?keys?|access[_-]?keys?|credentials?)\d*";

static NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    // oauth-token files and MCP client configs (which carry API-key headers) were readable in the 2026-12-08 audit.
    Regex::new(r"(?i)(^\.env(\..*)?$|secret|credential|oauth[-_.]?token|^mcp_config\.json$|\.pem$|\.key$|\.p12$|\.keystore$|^\.netrc$|^\.npmrc$|^\.pypirc$)")
        .unwrap()
});
static TEMPLATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(example|sample|template|dist)$").unwrap());
static CODE_EXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(py|pyi|js|jsx|mjs|cjs|ts|tsx|go|rs|swift|java|kt|rb|php|c|h|cs|sh|zsh|md|txt|html|css)$")
        .unwrap()
});
static CONFIG_EXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(json|ya?ml|toml|ini|env|properties|conf|cfg|example|sample|template|dist)$")
        .unwrap()
});
static KV_RE: LazyLock<Regex> = LazyLock::new(|| {
    let key = format!(r"(?:[\w-]*[_.-])?{WORD_PAT}(?:[_.-][\w-]*)?");
    Regex::new(&format!(
        r#"(?ix)(["']?\b{key}\b["']?\s*[:=]\s*)("(?:\\.|[^"\\])*"|'[^']*'|\[[^\]]*\]|[^\s,}}\]]+)"#
    ))
    .unwrap()
});
static WORD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i){WORD_PAT}")).unwrap());
static WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bsed\s+(?:-\w*\s+)*-i|\bperl\s+-\w*i|\btee\b|>>?").unwrap()
});
static HEREDOC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<<-?\s*['\x22]?(\w+)['\x22]?([^\n]*)\n.*?\n\s*\1\b").unwrap()
});
static SHELL_READER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:bash|sh|zsh|ssh)\b").unwrap());
static SEG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&&|\|\|?|;|\n").unwrap());
static REDIRECT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r">>?\s*([^\s|;&]+)").unwrap());
static GREP_QUIET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-\w*[clqL]").unwrap());
static GREP_REC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-\w*[rR]|--recursive").unwrap());
static JQ_KEYS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\.?\s*keys(_unsorted)?$|^\.?\s*\|?\s*keys$").unwrap()
});
static DIGITS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").unwrap());
static TOKENS_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)tokens?\b").unwrap());
static LIST_STR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:\\.|[^"\\])*"|'[^']*'"#).unwrap());

fn is_reader(prog: &str) -> bool {
    matches!(
        prog,
        "cat" | "head"
            | "tail"
            | "less"
            | "more"
            | "bat"
            | "sed"
            | "awk"
            | "grep"
            | "rg"
            | "jq"
            | "yq"
            | "strings"
            | "xxd"
            | "od"
            | "nl"
            | "base64"
            | "hexdump"
            | "diff"
            | "git"
            | "scp"
            | "rsync"
            | "openssl"
            | "column"
            | "sort"
            | "uniq"
            | "cut"
    )
}

fn is_git_read(sub: &str) -> bool {
    matches!(sub, "diff" | "show" | "blame" | "grep" | "cat-file" | "log")
}

fn placeholder(value: &str) -> bool {
    let v = value
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\'' | '[' | ']'))
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\''));
    matches!(v, "" | "null" | "true" | "false" | "{")
        || v.starts_with("${")
        || v.starts_with('<')
        || v.starts_with('$')
}

fn call_arg(full_text: &str, key: &str, key_start: usize) -> bool {
    let k = key.trim_start();
    if !k.contains('=') || k.starts_with('"') || k.starts_with('\'') {
        return false;
    }
    let before = full_text[..key_start].trim_end();
    before.ends_with('(') || before.ends_with(',')
}

fn benign(full_text: &str, key_group: &str, key_start: usize, val_group: &str) -> bool {
    let v = val_group.trim_matches(|c| c == '"' || c == '\'');
    placeholder(val_group)
        || call_arg(full_text, key_group, key_start)
        || (DIGITS_RE.is_match(v).unwrap_or(false)
            && TOKENS_KEY_RE.is_match(key_group).unwrap_or(false))
}

pub fn secret_level(path: &str) -> Option<&'static str> {
    let p = paths::expand_tilde(path);
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if NAME_RE.is_match(name).unwrap_or(false)
        && !TEMPLATE_RE.is_match(name).unwrap_or(false)
        && !CODE_EXT_RE.is_match(name).unwrap_or(false)
    {
        return Some("hard");
    }
    if p.components()
        .any(|c| c.as_os_str().to_string_lossy() == "code-index-out")
    {
        return None;
    }
    if !p.is_file() || !CONFIG_EXT_RE.is_match(name).unwrap_or(false) {
        return None;
    }
    let Ok(meta) = fs::metadata(&p) else {
        return None;
    };
    if meta.len() > 2_000_000 {
        return None;
    }
    let bytes = fs::read(&p).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    if secrets::SECRET_PATTERNS
        .iter()
        .any(|(_, re)| re.is_match(&text).unwrap_or(false))
    {
        return Some("hard");
    }
    let has_soft = KV_RE.captures_iter(&text).filter_map(|c| c.ok()).any(|c| {
        let m1 = c.get(1).unwrap();
        let m2 = c.get(2).unwrap();
        !benign(&text, m1.as_str(), m1.start(), m2.as_str())
    });
    if has_soft { Some("soft") } else { None }
}

pub fn mask(text: &str) -> String {
    let masked_kv = KV_RE
        .replace_all(text, |c: &fancy_regex::Captures| {
            let m0 = c.get(0).unwrap().as_str();
            let m1 = c.get(1).unwrap();
            let m2 = c.get(2).unwrap();
            if benign(text, m1.as_str(), m1.start(), m2.as_str()) {
                return m0.to_string();
            }
            let v = m2.as_str();
            if v.starts_with('[') {
                return format!("{}{}", m1.as_str(), LIST_STR_RE.replace_all(v, "\"***\""));
            }
            let q = match v.chars().next() {
                Some(ch @ ('"' | '\'')) => ch.to_string(),
                _ => String::new(),
            };
            format!("{}{q}***{q}", m1.as_str())
        })
        .into_owned();
    let mut out = masked_kv;
    for (_, re) in secrets::SECRET_PATTERNS.iter() {
        out = re.replace_all(&out, "***").into_owned();
    }
    out
}

fn git_sub(words: &[String]) -> &str {
    let mut it = words.iter().skip(1);
    while let Some(w) = it.next() {
        if w == "-C" || w == "-c" {
            let _ = it.next();
        } else if !w.starts_with('-') {
            return w.as_str();
        }
    }
    ""
}

fn expand_word(word: &str) -> Vec<String> {
    let expanded = paths::expand_tilde(word).to_string_lossy().into_owned();
    if expanded.contains('*') || expanded.contains('?') || expanded.contains('[') {
        if let Ok(paths_iter) = glob(&expanded) {
            let matched: Vec<String> = paths_iter
                .flatten()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            if !matched.is_empty() {
                return matched;
            }
        }
    }
    vec![word.to_string()]
}

fn bash_targets(cmd: &str) -> (Vec<(String, &'static str)>, Vec<String>, Vec<String>) {
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    let mut greps = Vec::new();

    let stripped = HEREDOC_RE
        .replace_all(cmd, |c: &fancy_regex::Captures| {
            let m0 = c.get(0).unwrap();
            let line_start = cmd[..m0.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let head = &cmd[line_start..m0.start()];
            if SHELL_READER_RE.is_match(head).unwrap_or(false) {
                m0.as_str().to_string()
            } else {
                c.get(2).map(|m| m.as_str()).unwrap_or("").to_string()
            }
        })
        .into_owned();

fn is_guard_show(words: &[String]) -> bool {
    let Some(w0) = words.first() else {
        return false;
    };
    let prog = Path::new(w0)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(w0);
    let is_guard = w0.ends_with("secret-read-guard")
        || w0.ends_with("secret-read-guard.py")
        || ((prog == "python" || prog == "python3")
            && words
                .get(1)
                .is_some_and(|w1| w1.ends_with("secret-read-guard.py")));
    is_guard && words.iter().any(|w| w == "--show")
}

    for seg in SEG_RE.split(&stripped).filter_map(|s| s.ok()) {
        let words = common::shlex_split(seg, true)
            .unwrap_or_else(|_| seg.split_whitespace().map(str::to_string).collect());
        if words.is_empty() || is_guard_show(&words) {
            continue;
        }
        let mut args: Vec<String> = words[1..]
            .iter()
            .filter(|w| !w.starts_with('-') && (w.contains('/') || w.contains('.')))
            .flat_map(|w| expand_word(w))
            .collect();

        let prog = Path::new(&words[0])
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&words[0]);

        if prog == "git" {
            args.retain(|a| paths::expand_tilde(a).is_file());
            if !is_git_read(git_sub(&words)) {
                args.clear();
            }
        }
        if matches!(prog, "cp" | "mv" | "scp" | "rsync" | "install" | "ln") {
            let last_w = words.last().map(String::as_str).unwrap_or("");
            if matches!(words[0].as_str(), "cp" | "mv")
                && matches!(last_w, "/dev/stdout" | "/dev/stderr" | "/dev/tty" | "-")
            {
                for f in args.iter().take(args.len().saturating_sub(1)) {
                    if let Some(lvl) = secret_level(f) {
                        reads.push((f.clone(), lvl));
                    }
                }
            }
            if let Some(last_a) = args.last() {
                if secret_level(last_a).is_some() {
                    writes.push(last_a.clone());
                }
            }
            if !args.is_empty() {
                args.pop();
            }
        }

        let files: Vec<String> = args
            .into_iter()
            .filter(|w| secret_level(w).is_some())
            .collect();

        for caps in REDIRECT_RE.captures_iter(seg).filter_map(|c| c.ok()) {
            if let Some(f) = caps.get(1).map(|m| m.as_str()) {
                if secret_level(f).is_some() {
                    writes.push(f.to_string());
                }
            }
        }

        if !files.is_empty()
            && matches!(words[0].as_str(), "sed" | "perl" | "tee")
            && (words[0] == "tee" || WRITE_RE.is_match(seg).unwrap_or(false))
        {
            writes.extend(files);
            continue;
        }

        let flags = words
            .iter()
            .filter(|w| w.starts_with('-'))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");

        if matches!(prog, "grep" | "rg") && GREP_QUIET_RE.is_match(&flags).unwrap_or(false) {
            continue;
        }
        if matches!(prog, "jq" | "yq")
            && words[1..].iter().any(|w| {
                let s = w.trim_matches(|c| c == '"' || c == '\'');
                JQ_KEYS_RE.is_match(s).unwrap_or(false)
            })
        {
            continue;
        }
        if is_reader(prog) {
            for f in &files {
                if let Some(lvl) = secret_level(f) {
                    reads.push((f.clone(), lvl));
                }
            }
        }
        let recursive = prog == "rg"
            || (prog == "grep" && GREP_REC_RE.is_match(&flags).unwrap_or(false));
        if recursive
            && !GREP_QUIET_RE.is_match(&flags).unwrap_or(false)
            && WORD_RE.is_match(seg).unwrap_or(false)
        {
            greps.push(seg.trim().to_string());
        }
    }
    (reads, writes, greps)
}

fn show_cmd() -> String {
    let exe = env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "aodd-hooks".to_string());
    format!("{exe} secret-read-guard --show")
}

fn read_msg(f: &str) -> String {
    format!(
        "secret-read-guard: {f} holds secrets - its values must never appear in this session. Read it masked instead: `{} {f}` (full structure, values ***).",
        show_cmd()
    )
}

fn soft_msg(f: &str) -> String {
    format!(
        "secret-read-guard (advice, not a block): {f} has secret-like keys; its values may land in this session. A masked view keeps the structure: `{} {f}`.",
        show_cmd()
    )
}

fn edit_msg(f: &str) -> String {
    format!(
        "secret-read-guard (advice, not a block): {f} holds secrets - do not echo real values into commands or files. If a value must change, give the user the file path and the exact command with a placeholder like <NEW_VALUE>."
    )
}

fn grep_msg(seg: &str) -> String {
    format!(
        "secret-read-guard (advice, not a block): `{seg}` may print secret values; add -l or exclude .env and key files."
    )
}

fn once(sid: Option<&str>, text: &str) -> bool {
    let Some(s) = sid else {
        return false;
    };
    if s.is_empty() {
        return false;
    }
    let dir = paths::state().join("secret-read-guard");
    let file = dir.join(paths::sanitize_id(s));
    let digest = paths::sha1_hex(text.as_bytes());
    let seen: Vec<String> = fs::read_to_string(&file)
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if seen.iter().any(|x| x == &digest) {
        return false;
    }
    let _ = fs::create_dir_all(&dir);
    let mut next = seen;
    next.push(digest);
    let _ = fs::write(&file, next.join("\n"));
    true
}

fn deny(reason: String) -> Value {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason
        }
    })
}

fn advise(sid: Option<&str>, text: String) -> Option<Value> {
    if once(sid, &text) {
        Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "additionalContext": text
            }
        }))
    } else {
        None
    }
}

pub fn decide(payload: &Value) -> Option<Value> {
    if env::var("SECRET_READ_GUARD").ok().as_deref() == Some("0") {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let inp = payload.get("tool_input").unwrap_or(&Value::Null);
    let sid = payload.get("session_id").and_then(Value::as_str);

    if matches!(tool, "Read" | "Edit" | "Write" | "MultiEdit") {
        let f = inp.get("file_path").and_then(Value::as_str).unwrap_or("");
        let lvl = secret_level(f)?;
        if tool != "Read" {
            return advise(sid, edit_msg(f));
        }
        return if lvl == "hard" {
            Some(deny(read_msg(f)))
        } else {
            advise(sid, soft_msg(f))
        };
    }

    if tool == "Bash" {
        let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
        let (reads, writes, greps) = bash_targets(cmd);
        if let Some((f, _)) = reads.iter().find(|(_, lvl)| *lvl == "hard") {
            return Some(deny(read_msg(f)));
        }
        let text = if let Some(w) = writes.first() {
            Some(edit_msg(w))
        } else if let Some((r, _)) = reads.first() {
            Some(soft_msg(r))
        } else {
            greps.first().map(|g| grep_msg(g))
        };
        return text.and_then(|t| advise(sid, t));
    }

    None
}

pub fn run(args: &[String]) -> i32 {
    if args.len() >= 2 && args[0] == "--show" {
        let p = paths::expand_tilde(&args[1]);
        match fs::read(&p) {
            Ok(bytes) => {
                println!("{}", mask(&String::from_utf8_lossy(&bytes)));
                return 0;
            }
            Err(e) => {
                eprintln!("secret-read-guard --show: cannot read {}: {e}", args[1]);
                return 1;
            }
        }
    }
    let Some(payload) = common::read_stdin_json() else {
        return 0;
    };
    if let Some(out) = decide(&payload) {
        println!("{out}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bash_payload(cmd: &str) -> Value {
        json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "tool_input": {"command": cmd},
        })
    }

    fn is_denied(out: Option<Value>) -> bool {
        out.and_then(|v| {
            v.pointer("/hookSpecificOutput/permissionDecision")
                .and_then(Value::as_str)
                .map(|d| d == "deny")
        })
        .unwrap_or(false)
    }

    #[test]
    fn show_exemption_requires_guard_as_program() {
        assert!(is_denied(decide(&bash_payload(
            "cat /x/proj/.env # secret-read-guard --show"
        ))));
        assert!(is_denied(decide(&bash_payload(
            "cat /x/proj/.env; echo secret-read-guard --show"
        ))));
        assert!(decide(&bash_payload(
            "python3 ~/.claude/hooks/secret-read-guard.py --show /x/proj/.env"
        ))
        .is_none());
    }
}
