//! PreToolUse guard that denies reading or printing secret files and keychain secrets.
//!
//! For Bash commands, any segment that names a secret file (by `secret_level`) is denied
//! regardless of program, including inside interpreter one-liners, subshells, and redirects,
//! unless it is a metadata-only command (`ls`, `stat`, `test`/`[`, `git check-ignore`,
//! `git status`, `git ls-files`, `file`) or `secret-read-guard --show`.
//! Remaining limit: a secret file name built at runtime (for example `'.e'+'nv'`) cannot
//! be caught by text matching.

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
    Regex::new(r#"(?s)<<-?\s*(?:(['"])(\w+)\1|\\(\w+))([^\n]*)\n.*?\n\s*(?:\2|\3)\b"#)
        .unwrap()
});
static SEG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&&|\|\|?|&|;|\n").unwrap());
static REDIRECT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r">>?\s*([^\s|;&]+)").unwrap());
static GREP_REC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-\w*[rR]|--recursive").unwrap());
static DIGITS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").unwrap());
static TOKENS_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)tokens?\b").unwrap());
// A `git commit` command with its arguments, quoted ones kept whole.
static COMMIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:^|[;&|\n])\s*git\s+(?:-[Cc]\s+[^\s'";&|]+\s+)*commit\b(?:'[^']*'|"(?:\\.|[^"\\])*"|[^'";&|\n])*"#,
    )
    .unwrap()
});
// A quoted message with nothing the shell would expand.
static MESSAGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(\s(?:-[a-zA-Z]*m\s*|--message(?:=|\s+)))('[^']*'|"[^"$`\\]*")"#).unwrap()
});
static LIST_STR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:\\.|[^"\\])*"|'[^']*'"#).unwrap());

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

/// Splits a Grep glob into its patterns, with `{a,b}` expanded.
fn glob_alternatives(glob: &str) -> Vec<String> {
    let (mut depth, mut patterns) = (0i32, vec![String::new()]);
    for c in glob.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' | ' ' if depth == 0 => {
                patterns.push(String::new());
                continue;
            }
            _ => {}
        }
        patterns.last_mut().unwrap().push(c);
    }
    let mut out = Vec::new();
    while let Some(p) = patterns.pop() {
        // innermost braces first; the cap stops a huge product of groups
        let group = p.find('}').and_then(|end| p[..end].rfind('{').map(|start| (start, end)));
        match group {
            Some((start, end)) if patterns.len() + out.len() < 256 => {
                for alt in p[start + 1..end].split(',') {
                    patterns.push(format!("{}{alt}{}", &p[..start], &p[end + 1..]));
                }
            }
            _ => out.push(p),
        }
    }
    out
}

// One file name per secret kind, for globs that spell a name with `?` or `[..]`.
const SECRET_PROBES: &[&str] = &[
    ".env", ".netrc", ".npmrc", ".pypirc", "x.pem", "x.key", "x.p12", "x.keystore",
    "credentials", "secrets", "oauth_token", "mcp_config.json",
];

fn glob_names_secret(pattern: &str) -> bool {
    if pattern.starts_with('!') {
        return false;
    }
    if secret_level(&pattern.replace(['*', '?'], "")) == Some("hard") {
        return true;
    }
    let name = pattern.rsplit('/').next().unwrap_or("");
    if !name.contains(['?', '[']) {
        return false;
    }
    let mut re = String::from("(?i)^");
    let mut in_class = false;
    for c in name.chars() {
        match c {
            '[' if !in_class => {
                in_class = true;
                re.push('[');
            }
            ']' if in_class => {
                in_class = false;
                re.push(']');
            }
            '!' if in_class && re.ends_with('[') => re.push('^'),
            '*' if !in_class => re.push_str(".*"),
            '?' if !in_class => re.push('.'),
            '-' | '^' if in_class => re.push(c),
            _ => re.push_str(&fancy_regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).is_ok_and(|re| SECRET_PROBES.iter().any(|p| re.is_match(p).unwrap_or(false)))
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

fn effective_words(words: &[String]) -> Vec<String> {
    let mut cleaned: Vec<String> = words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let mut s = w.as_str();
            if i == 0 {
                s = s.trim_start_matches(['(', '{']);
            }
            if i + 1 == words.len() {
                s = s.trim_end_matches([')', '}']);
            }
            (!s.is_empty()).then(|| s.to_string())
        })
        .collect();
    let mut idx = 0;
    while idx < cleaned.len() {
        let w = &cleaned[idx];
        let base = Path::new(w)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(w);
        if w.contains('=') && !w.starts_with('-') {
            idx += 1;
            continue;
        }
        if matches!(
            base,
            "env" | "command" | "builtin" | "nohup" | "nice" | "time" | "exec" | "sudo"
        ) {
            idx += 1;
            while idx < cleaned.len() && cleaned[idx].starts_with('-') {
                let flag = &cleaned[idx];
                idx += 1;
                if matches!(flag.as_str(), "-u" | "-C" | "-n" | "-S") && idx < cleaned.len() {
                    idx += 1;
                }
            }
            continue;
        }
        break;
    }
    cleaned.split_off(idx)
}

fn is_metadata_cmd(words: &[String], seg: &str) -> bool {
    if seg.contains("$(") || seg.contains('`') || seg.contains('<') || seg.contains(">(") {
        return false;
    }
    let eff = effective_words(words);
    let Some(first) = eff.first() else {
        return false;
    };
    let prog = Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(first);
    if matches!(prog, "ls" | "stat" | "test" | "[" | "[[" | "file") {
        return true;
    }
    if prog == "git" {
        return matches!(git_sub(&eff), "check-ignore" | "status" | "ls-files");
    }
    false
}

fn is_security_password_dump(words: &[String], seg: &str) -> bool {
    let eff = effective_words(words);
    let prog = eff
        .first()
        .and_then(|w| Path::new(w).file_name().and_then(|n| n.to_str()))
        .unwrap_or("");
    let has_sub = |slice: &[String]| {
        slice
            .iter()
            .any(|w| matches!(w.as_str(), "find-generic-password" | "find-internet-password"))
    };
    let has_wg = |slice: &[String]| {
        slice.iter().any(|w| {
            w.starts_with('-')
                && !w.starts_with("--")
                && (w.contains('w') || w.contains('g'))
        })
    };
    if prog == "security" && has_sub(&eff[1..]) && has_wg(&eff[1..]) {
        return true;
    }
    // Also catch `security find-generic-password -w` inside subshells or interpreter one-liners.
    if seg.contains("security")
        && (seg.contains("find-generic-password") || seg.contains("find-internet-password"))
    {
        let toks: Vec<String> = seg
            .split(|c: char| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '\'' | '"' | '`' | '(' | ')' | '{' | '}' | '[' | ']' | '<' | '>' | ',' | ';' | '|' | '&' | '='
                    )
            })
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        return has_sub(&toks) && has_wg(&toks);
    }
    false
}

fn extract_path_tokens(seg: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in seg.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '\'' | '"' | '`' | '(' | ')' | '{' | '}' | '[' | ']' | '<' | '>' | ',' | ';' | '|' | '&' | '=' | ':'
            )
    }) {
        let tok = raw.trim();
        if tok.is_empty() || tok == "." || tok == ".." || tok.starts_with('-') {
            continue;
        }
        if !tok.contains('/') && !tok.contains('.') {
            continue;
        }
        for expanded in expand_word(tok) {
            if !out.contains(&expanded) {
                out.push(expanded);
            }
        }
    }
    out
}

fn is_file_write_only_heredoc(head: &str, tail: &str) -> bool {
    let has_shell_meta = |s: &str| {
        s.contains('|')
            || s.contains(';')
            || s.contains('&')
            || s.contains("$(")
            || s.contains('`')
    };
    if has_shell_meta(head) || has_shell_meta(tail) {
        return false;
    }
    let words = common::shlex_split(head, true)
        .unwrap_or_else(|_| head.split_whitespace().map(str::to_string).collect());
    let eff = effective_words(&words);
    let prog = eff
        .first()
        .and_then(|w| Path::new(w).file_name().and_then(|n| n.to_str()))
        .unwrap_or("");
    match prog {
        "cat" => head.contains('>') || tail.contains('>'),
        "tee" => {
            head.contains('>')
                || tail.contains('>')
                || eff[1..].iter().any(|w| !w.starts_with('-'))
                || common::shlex_split(tail, true)
                    .unwrap_or_else(|_| tail.split_whitespace().map(str::to_string).collect())
                    .iter()
                    .any(|w| !w.starts_with('-'))
        }
        _ => false,
    }
}

fn bash_targets(cmd: &str) -> (Vec<(String, &'static str)>, Vec<String>, Vec<String>, bool) {
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    let mut greps = Vec::new();
    let mut keychain_dump = false;

    let stripped = HEREDOC_RE
        .replace_all(cmd, |c: &fancy_regex::Captures| {
            let m0 = c.get(0).unwrap();
            let line_start = cmd[..m0.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let head = &cmd[line_start..m0.start()];
            let tail = c.get(4).map(|m| m.as_str()).unwrap_or("");
            // Inside an outer quoted string (bash -c "...", python3 -c '...') the "heredoc" is not shell
            // syntax at this level, so its body may still run: only strip at top level.
            if common::shlex_split(&cmd[..line_start], false).is_ok()
                && is_file_write_only_heredoc(head, tail)
            {
                tail.to_string()
            } else {
                m0.as_str().to_string()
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
        || (matches!(prog, "aodd-hooks" | "aodd-hooks.exe")
            && words.get(1).is_some_and(|w1| w1 == "secret-read-guard"))
        || ((prog == "python" || prog == "python3")
            && words
                .get(1)
                .is_some_and(|w1| w1.ends_with("secret-read-guard.py")));
    is_guard && words.iter().any(|w| w == "--show")
}

    // Commit message text names files without reading them.
    let stripped = COMMIT_RE
        .replace_all(&stripped, |c: &fancy_regex::Captures| {
            let m = c.get(0).unwrap();
            // Balanced quotes before it = a real command, not text inside an outer string.
            if common::shlex_split(&stripped[..m.start()], false).is_err() {
                return m.as_str().to_string();
            }
            MESSAGE_RE.replace_all(m.as_str(), "${1}''").into_owned()
        })
        .into_owned();

    for seg in SEG_RE.split(&stripped).filter_map(|s| s.ok()) {
        let words = common::shlex_split(seg, true)
            .unwrap_or_else(|_| seg.split_whitespace().map(str::to_string).collect());
        if words.is_empty() || is_guard_show(&words) {
            continue;
        }
        if is_security_password_dump(&words, seg) {
            keychain_dump = true;
            continue;
        }
        if is_metadata_cmd(&words, seg) {
            continue;
        }

        let mut seg_writes = Vec::new();
        for caps in REDIRECT_RE.captures_iter(seg).filter_map(|c| c.ok()) {
            if let Some(f) = caps.get(1).map(|m| m.as_str()) {
                if secret_level(f).is_some() {
                    seg_writes.push(f.to_string());
                    writes.push(f.to_string());
                }
            }
        }

        let eff = effective_words(&words);
        let eff_prog = eff
            .first()
            .and_then(|w| Path::new(w).file_name().and_then(|n| n.to_str()))
            .unwrap_or("");
        if !seg.contains('<')
            && matches!(eff_prog, "sed" | "perl" | "tee")
            && (eff_prog == "tee" || WRITE_RE.is_match(seg).unwrap_or(false))
        {
            let direct_files: Vec<String> = eff[1..]
                .iter()
                .filter(|w| !w.starts_with('-') && (w.contains('/') || w.contains('.')))
                .flat_map(|w| expand_word(w))
                .filter(|w| secret_level(w).is_some())
                .collect();
            if !direct_files.is_empty() {
                writes.extend(direct_files);
                continue;
            }
        }

        for tok in extract_path_tokens(seg) {
            if seg_writes.contains(&tok) && !seg.contains('<') {
                continue;
            }
            if let Some(lvl) = secret_level(&tok) {
                reads.push((tok, lvl));
            }
        }

        let flags = words
            .iter()
            .filter(|w| w.starts_with('-'))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let recursive = eff_prog == "rg"
            || (eff_prog == "grep" && GREP_REC_RE.is_match(&flags).unwrap_or(false));
        if recursive && WORD_RE.is_match(seg).unwrap_or(false) {
            greps.push(seg.trim().to_string());
        }
    }
    (reads, writes, greps, keychain_dump)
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

    if tool == "Grep" || tool == "NotebookEdit" {
        // Only a target that names the secret file: a folder search would block nearly every project.
        let key = if tool == "Grep" { "path" } else { "notebook_path" };
        let f = inp.get(key).and_then(Value::as_str).unwrap_or("");
        let glob = inp.get("glob").and_then(Value::as_str).unwrap_or("");
        if let Some(g) = glob_alternatives(glob).iter().find(|g| glob_names_secret(g)) {
            return Some(deny(read_msg(g)));
        }
        return match secret_level(f)? {
            "hard" => Some(deny(read_msg(f))),
            _ => advise(sid, soft_msg(f)),
        };
    }

    if tool == "Bash" {
        let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
        let (reads, writes, greps, keychain_dump) = bash_targets(cmd);
        if keychain_dump {
            return Some(deny(
                "secret-read-guard: keychain password lookup (-w/-g) would print a secret into this session.".to_string(),
            ));
        }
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
        assert!(decide(&bash_payload(
            "aodd-hooks secret-read-guard --show /x/proj/.env"
        ))
        .is_none());
        assert!(decide(&bash_payload(
            "aodd-hooks.exe secret-read-guard --show /x/proj/.env"
        ))
        .is_none());
        assert!(is_denied(decide(&bash_payload(
            "aodd-hooks other-cmd --show /x/proj/.env"
        ))));
    }

    #[test]
    fn denies_interpreters_subshells_redirects_wrappers_and_keychain() {
        for cmd in [
            r#"python3 -c "open('.env').read()""#,
            r#"node -e "require('fs').readFileSync('.env')""#,
            r#"perl -e "open(F, '.env'); print <F>""#,
            r#"ruby -e "puts File.read('.env')""#,
            "cp .env x",
            "vim -es -c '%p' .env",
            "cat<.env",
            "(cat .env)",
            "env cat .env",
            "command cat .env",
            "security find-generic-password -w -s myservice",
            "security find-internet-password -g -s myservice",
            "ls $(cat .env)",
            "ls <.env",
            "ls .env & cat .env",
            "git commit -m 'x' .env && cat .env",
            "git commit -m \"$(cat .env)\"",
            "echo \"; git commit -m '\" ; cat .env ; echo \"'\"",
            "ls .env && cat .env",
            "ls .env || cat .env",
            "ls >(cat .env)",
            "python3 - <<'EOF'\nprint(open('.env').read())\nEOF",
            "cat <<'EOF2' | bash\ncat .env\nEOF2",
            "cat <<'EOF2' | dash\ncat .env\nEOF2",
            "cat <<EOF > notes.md\n$(cat .env)\nEOF",
            "cat <<EOF > notes.md\n`cat .env`\nEOF",
            "tee notes.md <<EOF\n$(cat .env)\nEOF",
            "tee -a <<'EOF'\ncat .env\nEOF",
            "tee <<'EOF' -a\ncat .env\nEOF",
            "bash -c \"\ncat <<'EOF' > notes.md\n$(cat .env)\nEOF\n\"",
            "python3 -c '\n\"\"\"\ncat <<\"EOF\" > notes.md\n\"\"\"\nprint(open(\".env\").read())\n\"\"\"\nEOF\n\"\"\"\n'",
        ] {
            assert!(
                is_denied(decide(&bash_payload(cmd))),
                "expected deny for: {cmd}"
            );
        }
    }

    #[test]
    fn allows_metadata_commands_and_safe_security_calls() {
        for cmd in [
            "ls -la .env",
            "ls -la .env && echo ok",
            "ls -la .env || echo ok",
            "stat .env",
            "test -f .env",
            "[ -f .env ]",
            "git check-ignore .env",
            "git status .env",
            "git ls-files .env",
            "file .env",
            "security find-generic-password -s myservice",
            "git commit -m 'fix secret handling'",
            "git commit -m 'document .env usage'",
            "git add a && git -C repo commit -am \"document .env usage\"",
            "git commit --message='document .env usage' -m 'and .npmrc'",
            "echo FOO=bar >> .env",
            "git commit -m 'update secret_read_guard.rs'",
            "cat <<'EOF' > notes.md\ncat .env\nEOF",
            r#"cat <<"EOF" > notes.md
cat .env
EOF"#,
            "cat <<\\EOF > notes.md\ncat .env\nEOF",
            "cat > notes.md <<'EOF'\ncat .env\nEOF",
            "tee notes.md <<'EOF'\ncat .env\nEOF",
            "tee -a notes.md <<'EOF'\ncat .env\nEOF",
            "tee <<'EOF' notes.md\ncat .env\nEOF",
        ] {
            assert!(
                !is_denied(decide(&bash_payload(cmd))),
                "expected allow for: {cmd}"
            );
        }
    }

    #[test]
    fn grep_and_notebook_edit_on_a_secret_file() {
        let call = |tool: &str, input: Value| decide(&json!({"tool_name": tool, "tool_input": input, "session_id": "g"}));
        assert!(is_denied(call("Grep", json!({"pattern": "K", "path": "/x/.env"}))));
        assert!(is_denied(call("Grep", json!({"pattern": "K", "path": "/x", "glob": ".env*"}))));
        assert!(is_denied(call("Grep", json!({"pattern": "K", "glob": "**/*.pem"}))));
        assert!(!is_denied(call("Grep", json!({"pattern": ".env", "path": "/x/src", "glob": "*.rs"}))));
        assert!(!is_denied(call("Grep", json!({"pattern": "K", "path": "/x/.env.example"}))));
        for g in ["*.{pem,ts}", ".env?", "[.]env", "?env", ".en?", ".en[vw]", "**/{a,.env}", "src/*.{ts,key}"] {
            assert!(is_denied(call("Grep", json!({"pattern": "K", "glob": g}))), "expected deny: {g}");
        }
        for g in ["*.{ts,tsx}", "**/*.{js,json}", "{src,lib}/**/*.rs", "*.[ch]", "!*.pem", "*.?s", "file?.txt"] {
            assert!(!is_denied(call("Grep", json!({"pattern": "K", "glob": g}))), "expected allow: {g}");
        }
        // limit: a folder search is not blocked, only a path or glob that names the secret file
        assert!(!is_denied(call("Grep", json!({"pattern": "K", "path": "/x"}))));
        assert!(is_denied(call("NotebookEdit", json!({"notebook_path": "/x/secrets.ipynb"}))));
        assert!(!is_denied(call("NotebookEdit", json!({"notebook_path": "/x/analysis.ipynb"}))));
    }
}
