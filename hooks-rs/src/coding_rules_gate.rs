use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::{common, paths};

const CODE_EXT: &str = "py|js|jsx|mjs|cjs|ts|tsx|swift|go|rs|java|kt|kts|c|h|m|mm|cpp|cc|cxx|hpp|hh|cs|rb|php|gd|sh|lua|dart|scala|vue|svelte";
const RULE: &str = "rules/coding.md";
const ARCH: &str = "ARCHITECTURE.md";
const READERS: &[&str] = &[
    "cat", "sed", "head", "tail", "less", "more", "bat", "nl", "awk", "grep", "rg", "rtk",
];

static CODE_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"[\w./+~$-]+\.(?:{CODE_EXT})\b")).unwrap());
static CODE_PATH_FULL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^[\w./+~$-]+\.(?:{CODE_EXT})$")).unwrap());
static SHELL_WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\bsed\s+(?:-\w*\s+)*-i|\bperl\s+-\w*i|\btee\b|>>?\s*[\w./+~$-]+\.(?:{CODE_EXT})\b"
    ))
    .unwrap()
});
static PY_WRITE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"open\([^)]*['"][wa]\+?['"]|\.write_text\("#).unwrap());
static PY_TARGET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"open\(\s*[rbfu]*['"]([^'"]+)['"]\s*,[^)]*['"][wa]\+?['"]|Path\(\s*['"]([^'"]+)['"]\s*\)\.write_text\("#,
    )
    .unwrap()
});
static HEREDOC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ms)^(?P<head>[^\n]*?)<<-?\s*['\x22]?(?P<tag>\w+)['\x22]?[^\n]*\n.*?^\s*(?P=tag)\s*$").unwrap()
});
static INTERPRETER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:^|[|;&(]|\b(?:sudo|env|time|command|exec)\b)\s*(?:\w+=\S*\s+)*(?:[\w./~$-]*/)?(?:python3?|node|ruby|perl|bash|sh|zsh|swift|deno|bun)\b",
    )
    .unwrap()
});
static QUOTED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"'[^']*'|"(?:\\.|[^"\\])*""#).unwrap());
static PATCH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bgit\s+apply\b|\bpatch\s+-").unwrap());
static SEG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&&|\|\|").unwrap());

fn rule_file() -> Option<PathBuf> {
    let raw = env::var("AODD_CODING_RULES").ok().filter(|v| !v.is_empty());
    let f = match raw {
        Some(r) => paths::expand_env_path(&r),
        None => paths::claude_home().join(RULE),
    };
    f.is_file().then_some(f)
}

pub(crate) fn marker(sid: &str, kind: &str) -> PathBuf {
    let base = env::var("CODING_RULES_GATE_STATE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| paths::expand_env_path(&v))
        .unwrap_or_else(|| paths::state().join("coding-rules-gate"));
    // session_id comes from the hook payload: keep it a single path component.
    base.join(format!("{}.{kind}", paths::sanitize_id(sid)))
}

fn drop_data_heredocs(cmd: &str) -> String {
    HEREDOC_RE
        .replace_all(cmd, |caps: &fancy_regex::Captures| {
            let head = caps.name("head").map(|m| m.as_str()).unwrap_or("");
            if INTERPRETER_RE.is_match(head).unwrap_or(false) {
                caps.get(0).unwrap().as_str().to_string()
            } else {
                head.to_string()
            }
        })
        .into_owned()
}

fn bare(cmd: &str) -> String {
    let dropped = drop_data_heredocs(cmd);
    QUOTED_RE.replace_all(&dropped, "").into_owned()
}

fn py_write_paths(text: &str) -> String {
    let writes = PY_WRITE_RE.find_iter(text).count();
    if writes == 0 {
        return String::new();
    }
    let literal: Vec<String> = PY_TARGET_RE
        .captures_iter(text)
        .filter_map(|c| c.ok())
        .filter_map(|c| {
            c.get(1)
                .or_else(|| c.get(2))
                .map(|m| m.as_str().to_string())
        })
        .collect();
    let paths: Vec<String> = if literal.len() >= writes {
        literal
    } else {
        CODE_PATH_RE
            .find_iter(text)
            .filter_map(|m| m.ok())
            .map(|m| m.as_str().to_string())
            .collect()
    };
    paths
        .into_iter()
        .filter(|p| CODE_PATH_RE.is_match(p).unwrap_or(false))
        .collect::<Vec<_>>()
        .join(" ")
}

fn write_texts(cmd: &str) -> Vec<String> {
    let b = bare(cmd);
    let mut out: Vec<String> = SEG_RE
        .split(&b)
        .filter_map(|s| s.ok())
        .filter(|s| {
            SHELL_WRITE_RE.is_match(s).unwrap_or(false)
                && CODE_PATH_RE.is_match(s).unwrap_or(false)
        })
        .map(str::to_string)
        .collect();
    let dropped = drop_data_heredocs(cmd);
    for seg in SEG_RE.split(&dropped).filter_map(|s| s.ok()) {
        let p = py_write_paths(seg);
        if !p.is_empty() {
            out.push(p);
        }
    }
    out
}

fn is_code_write(tool: &str, inp: &Value) -> bool {
    if matches!(tool, "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
        let path = inp
            .get("file_path")
            .or_else(|| inp.get("notebook_path"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let name = path.rsplit('/').next().unwrap_or(path);
        return CODE_PATH_FULL_RE.is_match(name).unwrap_or(false) || path.ends_with(".ipynb");
    }
    if tool == "Bash" {
        let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
        if !write_texts(cmd).is_empty() {
            return true;
        }
        let b = bare(cmd);
        return SEG_RE
            .split(&b)
            .filter_map(|s| s.ok())
            .any(|s| PATCH_RE.is_match(s).unwrap_or(false));
    }
    false
}

fn reads_file(tool: &str, inp: &Value, name: &str) -> bool {
    if tool == "Read" {
        return inp
            .get("file_path")
            .and_then(Value::as_str)
            .is_some_and(|p| p.ends_with(name));
    }
    if tool == "Bash" {
        let cmd = inp.get("command").and_then(Value::as_str).unwrap_or("");
        if !cmd.contains(name) {
            return false;
        }
        return READERS.iter().any(|w| {
            Regex::new(&format!(r#"(?:^|[;&|(\s'"]){w}\s"#))
                .ok()
                .is_some_and(|re| re.is_match(cmd).unwrap_or(false))
        });
    }
    false
}

fn find_arch(start: &Path) -> Option<PathBuf> {
    let expanded = paths::expand_tilde(&start.to_string_lossy());
    let p = paths::resolve_path(&expanded);
    let mut cur = Some(p.as_path());
    while let Some(d) = cur {
        if d.join(ARCH).is_file() {
            return Some(d.to_path_buf());
        }
        if d.join(".git").exists() {
            return None;
        }
        cur = d.parent();
    }
    None
}

fn bash_target(cmd: &str) -> Option<String> {
    let joined = write_texts(cmd).join(" ");
    let py = py_write_paths(&drop_data_heredocs(cmd));
    for text in [joined, py] {
        for m in CODE_PATH_RE.find_iter(&text).filter_map(|m| m.ok()) {
            let s = m.as_str();
            if s.starts_with('/') || s.starts_with('~') || s.starts_with("$HOME/") {
                return Some(s.replacen("$HOME", "~", 1));
            }
        }
    }
    None
}

fn arch_key(root: &Path) -> String {
    let hex = paths::sha1_hex(root.to_string_lossy().as_bytes());
    format!("arch-{}", &hex[..10])
}

fn first_time(m: &Path) -> bool {
    if m.exists() {
        return false;
    }
    common::touch_file(m);
    true
}

pub fn decide_pre(payload: &Value) -> Option<Value> {
    if env::var("CODING_RULES_GATE").ok().as_deref() == Some("0") {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let inp = payload.get("tool_input").unwrap_or(&Value::Null);
    let sid = payload.get("session_id").and_then(Value::as_str)?;
    if sid.is_empty() || !is_code_write(tool, inp) {
        return None;
    }
    let target = inp
        .get("file_path")
        .or_else(|| inp.get("notebook_path"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| bash_target(inp.get("command").and_then(Value::as_str).unwrap_or("")));
    let start_dir: PathBuf = match target {
        Some(t) => paths::expand_tilde(&t)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
        None => payload
            .get("cwd")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
    };
    let arch = find_arch(&start_dir);
    let mut missing = Vec::new();
    if let Some(rule) = rule_file() {
        if !marker(sid, "read").exists() && first_time(&marker(sid, "advised")) {
            missing.push(format!(
                "coding-rules-gate (advice, not a block): this session has not read {}; read it before more code edits.",
                rule.display()
            ));
        }
    }
    if let Some(a) = arch {
        let k = arch_key(&a);
        if !marker(sid, &k).exists() && first_time(&marker(sid, &format!("{k}-advised"))) {
            missing.push(format!(
                "coding-rules-gate (advice, not a block): this project has {}; read it before more code edits here.",
                a.join(ARCH).display()
            ));
        }
    }
    if missing.is_empty() {
        return None;
    }
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": missing.join(" ")
        }
    }))
}

pub fn record_post(payload: &Value) {
    let Some(sid) = payload.get("session_id").and_then(Value::as_str) else {
        return;
    };
    if sid.is_empty() {
        return;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let inp = payload.get("tool_input").unwrap_or(&Value::Null);
    if reads_file(tool, inp, "coding.md") {
        common::touch_file(&marker(sid, "read"));
    }
    if reads_file(tool, inp, ARCH) {
        let start: PathBuf = if tool == "Read" {
            inp.get("file_path")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            payload
                .get("cwd")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        };
        if let Some(arch) = find_arch(&start) {
            common::touch_file(&marker(sid, &arch_key(&arch)));
        }
    }
}

pub fn run(args: &[String]) {
    let mode = args.first().map(String::as_str).unwrap_or("");
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    match mode {
        "pre" => {
            if let Some(out) = decide_pre(&payload) {
                println!("{out}");
            }
        }
        "post" => record_post(&payload),
        _ => {}
    }
}
