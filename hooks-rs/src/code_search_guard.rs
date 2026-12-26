use fancy_regex::Regex;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use crate::{common, paths};

const GATE_MSG: &str = "search-first (advice, not a block): prefer `project_search` (text + graph hits in one call) before raw code search. Shown once per session.";
const NUDGE_MSG: &str = "A code-search backend is configured: use `project_search` to explore; read a file when you need to edit specific lines.";

static SEG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&&|\|\||;|\n").unwrap());
static ENV_ASSIGN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\w+=").unwrap());
static SHORT_FLAGS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-[nrilLhHvscqwoEFIPaUbz]+$").unwrap());
static META_CHARS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[*?\[\]${}`<>]").unwrap());

fn is_raw_search_prog(name: &str) -> bool {
    matches!(
        name,
        "grep" | "egrep" | "fgrep" | "rg" | "ripgrep" | "ag" | "ack" | "fd" | "find"
    )
}

fn is_code_ext(p: &Path) -> bool {
    let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "py" | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "swift"
            | "go"
            | "rs"
            | "java"
            | "kt"
            | "kts"
            | "c"
            | "h"
            | "m"
            | "mm"
            | "cpp"
            | "cc"
            | "cxx"
            | "hpp"
            | "cs"
            | "rb"
            | "php"
            | "gd"
            | "sh"
            | "lua"
            | "dart"
            | "scala"
            | "vue"
            | "svelte"
    )
}

fn find_root(cwd: &Path) -> Option<PathBuf> {
    let p = paths::resolve_path(cwd);
    let mut cur = Some(p.as_path());
    while let Some(d) = cur {
        if d.join(".git").exists() {
            return Some(d.to_path_buf());
        }
        cur = d.parent();
    }
    None
}

fn index_cmd(root: &Path) -> Option<Vec<String>> {
    let custom = env::var("AODD_INDEX_CMD").unwrap_or_default();
    let custom = custom.trim();
    if !custom.is_empty() {
        let words = common::shlex_split(custom, false)
            .unwrap_or_else(|_| custom.split_whitespace().map(str::to_string).collect());
        let root_s = root.to_string_lossy();
        return Some(
            words
                .into_iter()
                .map(|w| w.replace("{root}", &root_s))
                .collect(),
        );
    }
    let script = paths::claude_home()
        .join("scripts")
        .join("lib")
        .join("project_search.py");
    if script.is_file() {
        return Some(vec![
            "python3".to_string(),
            script.to_string_lossy().into_owned(),
            "index".to_string(),
            root.to_string_lossy().into_owned(),
        ]);
    }
    None
}

fn first_words(segment: &str) -> Vec<String> {
    let head = segment.split('|').next().unwrap_or("");
    let mut words = common::shlex_split(head, false)
        .unwrap_or_else(|_| head.split_whitespace().map(str::to_string).collect());
    let mut idx = 0;
    while idx < words.len() {
        let w = &words[idx];
        let base = Path::new(w)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(w);
        if ENV_ASSIGN_RE.is_match(w).unwrap_or(false)
            || matches!(base, "sudo" | "time" | "command" | "nohup" | "env")
        {
            idx += 1;
        } else {
            break;
        }
    }
    words.drain(..idx);
    words
}

fn non_code_targets(words: &[String], cwd: &Path) -> bool {
    let name = Path::new(&words[0])
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&words[0]);
    let args = &words[1..];
    let mut paths_list = Vec::new();
    let mut pattern = name == "find";
    let mut options = true;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if name == "find" && (arg.starts_with('-') || arg.starts_with('(') || arg.starts_with('!'))
        {
            break;
        }
        if options && arg == "--" {
            options = false;
        } else if options && arg.starts_with('-') {
            let option = arg.split('=').next().unwrap_or(arg);
            let takes_value = matches!(
                option,
                "-e" | "--regexp"
                    | "-f"
                    | "--file"
                    | "-g"
                    | "--glob"
                    | "--iglob"
                    | "-t"
                    | "--type"
                    | "-T"
                    | "--type-not"
                    | "-A"
                    | "-B"
                    | "-C"
                    | "--after-context"
                    | "--before-context"
                    | "--context"
                    | "-m"
                    | "--max-count"
                    | "--include"
                    | "--exclude"
                    | "--exclude-dir"
            );
            let is_flag = matches!(
                arg.as_str(),
                "--fixed-strings"
                    | "--ignore-case"
                    | "--line-number"
                    | "--recursive"
                    | "--hidden"
                    | "--files-with-matches"
                    | "--files-without-match"
                    | "--word-regexp"
                    | "--no-heading"
            );
            if takes_value {
                if !arg.contains('=') {
                    i += 1;
                    if i >= args.len() {
                        return false;
                    }
                }
                if matches!(option, "-e" | "--regexp" | "-f" | "--file") {
                    pattern = true;
                }
            } else if !is_flag && !SHORT_FLAGS_RE.is_match(arg).unwrap_or(false) {
                return false;
            }
        } else if !pattern {
            pattern = true;
        } else {
            paths_list.push(arg.as_str());
        }
        i += 1;
    }
    !paths_list.is_empty()
        && paths_list.iter().all(|p| {
            !META_CHARS_RE.is_match(p).unwrap_or(true)
                && cwd.join(p).is_file()
                && !is_code_ext(Path::new(p))
        })
}

fn is_raw_search(command: &str, cwd: &Path) -> bool {
    SEG_RE
        .split(command)
        .filter_map(|s| s.ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|seg| {
            let w = first_words(seg);
            if w.is_empty() {
                return false;
            }
            let base = Path::new(&w[0])
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&w[0]);
            is_raw_search_prog(base) && !non_code_targets(&w, cwd)
        })
}

fn uses_search(command: &str) -> bool {
    let names: HashSet<String> = env::var("AODD_SEARCH_CLI")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for seg in SEG_RE
        .split(command)
        .filter_map(|s| s.ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let w = first_words(seg);
        if w.is_empty() {
            continue;
        }
        let head = Path::new(&w[0])
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&w[0]);
        if names.contains(head) && w.get(1).map(String::as_str) != Some("index") {
            return true;
        }
        if head.starts_with("python")
            && w.len() >= 3
            && Path::new(&w[1]).file_name().and_then(|n| n.to_str()) == Some("project_search.py")
            && w[2] != "index"
        {
            return true;
        }
    }
    false
}

fn state_dir() -> PathBuf {
    env::var("AODD_SEARCH_GUARD_STATE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| paths::expand_env_path(&v))
        .unwrap_or_else(|| paths::state().join("search-guard"))
}

pub(crate) fn marker(sid: &str, root: &Path, kind: &str) -> PathBuf {
    let key = &paths::sha1_hex(root.to_string_lossy().as_bytes())[..10];
    // session_id comes from the hook payload: keep it a single path component.
    state_dir().join(format!("{}-{key}.{kind}", paths::sanitize_id(sid)))
}

fn index_marker(root: &Path) -> PathBuf {
    let key = &paths::sha1_hex(root.to_string_lossy().as_bytes())[..10];
    state_dir().join(format!("index-{key}"))
}

fn guard_enabled() -> bool {
    let mode = env::var("AODD_SEARCH_GUARD").unwrap_or_default();
    match mode.trim().to_ascii_lowercase().as_str() {
        "0" | "off" => false,
        "1" | "on" => true,
        _ => {
            let backend_disabled = env::var("CODE_SEARCH_BACKEND")
                .is_ok_and(|b| b.trim().eq_ignore_ascii_case("none"));
            if backend_disabled {
                return false;
            }
            let has_index = env::var("AODD_INDEX_CMD").is_ok_and(|v| !v.trim().is_empty());
            let has_graph = env::var("AODD_CODE_GRAPH_BIN").is_ok_and(|v| !v.trim().is_empty());
            has_index || has_graph
        }
    }
}

pub fn decide_pre(payload: &Value) -> Option<Value> {
    if !guard_enabled() {
        return None;
    }
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let root = find_root(&cwd)?;
    let has_cli = !env::var("AODD_SEARCH_CLI").unwrap_or_default().trim().is_empty();
    let has_graph = !env::var("AODD_CODE_GRAPH_BIN").unwrap_or_default().trim().is_empty();
    if index_cmd(&root).is_none() && !has_cli && !has_graph {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let inp = payload.get("tool_input").unwrap_or(&Value::Null);
    let sid = payload.get("session_id").and_then(Value::as_str)?;
    if sid.is_empty() {
        return None;
    }
    let msg = if tool == "Grep"
        || (tool == "Bash"
            && is_raw_search(inp.get("command").and_then(Value::as_str).unwrap_or(""), &cwd))
    {
        GATE_MSG
    } else if matches!(tool, "Read" | "Glob") {
        let target = inp
            .get("file_path")
            .or_else(|| inp.get("pattern"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !is_code_ext(Path::new(target)) {
            return None;
        }
        NUDGE_MSG
    } else {
        return None;
    };

    let nudged = marker(sid, &root, "nudged");
    if nudged.exists() || marker(sid, &root, "used").exists() {
        return None;
    }
    common::touch_file(&nudged);
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": msg
        }
    }))
}

pub fn record_post(payload: &Value) {
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let Some(root) = find_root(&cwd) else {
        return;
    };
    let Some(sid) = payload.get("session_id").and_then(Value::as_str) else {
        return;
    };
    if sid.is_empty() {
        return;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let cmd = payload
        .get("tool_input")
        .and_then(|v| v.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if tool == "project_search"
        || tool.ends_with("__project_search")
        || (tool == "Bash" && uses_search(cmd))
    {
        common::touch_file(&marker(sid, &root, "used"));
    }
}

fn mtime_secs(p: &Path) -> f64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn changed_since_index(root: &Path) -> Vec<String> {
    let m = index_marker(root);
    let built = if m.exists() { mtime_secs(&m) } else { 0.0 };
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain", "-z"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let entries: Vec<&str> = stdout.split('\0').collect();
    let mut changed = HashSet::new();
    let mut i = 0;
    while i < entries.len() {
        let e = entries[i];
        i += 1;
        if e.len() < 4 {
            continue;
        }
        let status = &e[..2];
        let path = &e[3..];
        if status.starts_with('R') || status.starts_with('C') {
            i += 1;
        }
        if !is_code_ext(Path::new(path)) {
            continue;
        }
        let f = root.join(path);
        if status.contains('D') || (f.is_file() && mtime_secs(&f) > built + 0.5) {
            changed.insert(path.to_string());
        }
    }
    let mut sorted: Vec<String> = changed.into_iter().collect();
    sorted.sort();
    sorted
}

pub fn decide_stop(payload: &Value) -> Option<Value> {
    if payload
        .get("stop_hook_active")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || !guard_enabled()
        || env::var("AODD_INDEX_ON_STOP").ok().as_deref() != Some("1")
    {
        return None;
    }
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let root = find_root(&cwd)?;
    let cmd = index_cmd(&root)?;
    let changed = changed_since_index(&root);
    if changed.is_empty() {
        return None;
    }
    let res = Command::new(&cmd[0]).args(&cmd[1..]).current_dir(&root).output();
    match res {
        Ok(r) if r.status.success() => {
            common::touch_file(&index_marker(&root));
            Some(json!({
                "systemMessage": format!("search index refreshed ({} changed file(s))", changed.len())
            }))
        }
        Ok(r) => {
            let rc = r.status.code().unwrap_or(1);
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&r.stdout),
                String::from_utf8_lossy(&r.stderr)
            );
            let lines: Vec<&str> = combined.trim().lines().collect();
            let tail = lines[lines.len().saturating_sub(2)..].join(" ");
            let tail_short: String = tail.chars().take(240).collect();
            Some(json!({
                "systemMessage": format!("search index update failed (exit {rc}): {tail_short}")
            }))
        }
        Err(e) => Some(json!({
            "systemMessage": format!("search index update failed (exit 127): {e}")
        })),
    }
}

pub fn run(args: &[String]) {
    let mode = args.first().map(String::as_str).unwrap_or("");
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    let out = match mode {
        "pre" => decide_pre(&payload),
        "post" => {
            record_post(&payload);
            None
        }
        "stop" => decide_stop(&payload),
        _ => None,
    };
    if let Some(v) = out {
        println!("{v}");
    }
}
