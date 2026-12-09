use fancy_regex::Regex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use crate::{common, paths};

const MEDIUM_FILES: usize = 5;
const EDIT_TOOLS: &[&str] = &[
    "Edit",
    "Write",
    "MultiEdit",
    "write_to_file",
    "write_file",
    "replace_file_content",
    "edit_file",
    "multi_replace_file_content",
];

static VERDICT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^verdict:\s*(\w+)").unwrap());
static PROGRESS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(ai-sdlc|dev|qa)-task-progress\.md$").unwrap());
static NOT_WORK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(/agent-memory[^/]*/|/memory/|/\.aodd/|/\.claude/plans/|/scratchpad/|^/tmp/|^/private/(tmp|var)/)")
        .unwrap()
});
static PATCH_FILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\*\*\* (?:Add|Update|Delete) File: (.+?)\s*$").unwrap());

fn scan(transcript: &Path) -> (HashSet<PathBuf>, bool, HashMap<String, String>) {
    let mut paths_set = HashSet::new();
    let mut audited = false;
    let mut edited = HashMap::new();
    let Ok(f) = File::open(transcript) else {
        return (paths_set, audited, edited);
    };
    for line in BufReader::new(f).lines().map_while(Result::ok) {
        if !line.contains("task-progress")
            && !line.contains("auditor")
            && !line.contains("apply_patch")
            && !EDIT_TOOLS.iter().any(|t| line.contains(t))
        {
            continue;
        }
        let Ok(data) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let ts = data
            .get("timestamp")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        if let Some(content) = data
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
        {
            for b in content {
                if b.get("type").and_then(Value::as_str) != Some("tool_use") {
                    continue;
                }
                let inp = b.get("input").unwrap_or(&Value::Null);
                if inp.get("subagent_type").and_then(Value::as_str) == Some("auditor") {
                    audited = true;
                }
                let fp = inp.get("file_path").and_then(Value::as_str).unwrap_or("");
                let name = b.get("name").and_then(Value::as_str).unwrap_or("");
                if EDIT_TOOLS.contains(&name)
                    && !fp.is_empty()
                    && !NOT_WORK_RE.is_match(fp).unwrap_or(false)
                {
                    edited.insert(fp.to_string(), ts.clone());
                }
                if PROGRESS_RE.is_match(fp).unwrap_or(false) {
                    paths_set.insert(PathBuf::from(fp));
                }
            }
        }

        if let Some(pl) = data.get("payload").and_then(Value::as_object) {
            if pl.get("name").and_then(Value::as_str) == Some("apply_patch") {
                let input = pl.get("input").and_then(Value::as_str).unwrap_or("");
                for caps in PATCH_FILE_RE.captures_iter(input).filter_map(|c| c.ok()) {
                    if let Some(fp) = caps.get(1).map(|m| m.as_str()) {
                        if !NOT_WORK_RE.is_match(fp).unwrap_or(false) {
                            edited.insert(fp.to_string(), ts.clone());
                        }
                        if PROGRESS_RE.is_match(fp).unwrap_or(false) {
                            paths_set.insert(PathBuf::from(fp));
                        }
                    }
                }
            }
        }

        if let Some(tcs) = data.get("tool_calls").and_then(Value::as_array) {
            for tc in tcs {
                let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
                let args = tc.get("args").unwrap_or(&Value::Null);
                if name == "invoke_subagent" {
                    if let Some(subs) = args.get("Subagents").and_then(Value::as_array) {
                        if subs.iter().any(|s| {
                            s.get("TypeName").and_then(Value::as_str) == Some("auditor")
                                || s.get("Role").and_then(Value::as_str)
                                    == Some("Independent Auditor")
                        }) {
                            audited = true;
                        }
                    }
                }
                let fp = args
                    .get("TargetFile")
                    .or_else(|| args.get("AbsolutePath"))
                    .or_else(|| args.get("Path"))
                    .or_else(|| args.get("file_path"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if EDIT_TOOLS.contains(&name)
                    && !fp.is_empty()
                    && !NOT_WORK_RE.is_match(fp).unwrap_or(false)
                {
                    edited.insert(fp.to_string(), ts.clone());
                }
                if PROGRESS_RE.is_match(fp).unwrap_or(false) {
                    paths_set.insert(PathBuf::from(fp));
                }
            }
        }
    }
    (paths_set, audited, edited)
}

fn collect_audit_files(dir: &Path, sid8: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let suffix = format!("-{sid8}.md");
    for e in entries.flatten() {
        let p = e.path();
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            if name.starts_with("audit-") && name.ends_with(&suffix) {
                out.push(p);
            }
        }
    }
}

fn audit_report(transcript: &Path, reports: &Path) -> (Option<PathBuf>, Option<String>) {
    if !reports.is_dir() {
        return (None, None);
    }
    let sid8 = paths::session_id(transcript);
    let mut found = Vec::new();
    collect_audit_files(reports, &sid8, &mut found);
    collect_audit_files(&reports.join("done"), &sid8, &mut found);
    if found.is_empty() {
        return (None, None);
    }
    found.sort_by(|a, b| {
        let date_key = |p: &Path| -> (String, u128) {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            let date_part: String = name
                .split_once('-')
                .map(|(_, rest)| rest.chars().take(10).collect())
                .unwrap_or_default();
            let mtime = fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (date_part, mtime)
        };
        date_key(a).cmp(&date_key(b))
    });
    let newest = found.pop().unwrap();
    let content = fs::read_to_string(&newest).unwrap_or_default();
    let verdict = VERDICT_RE
        .captures(&content)
        .ok()
        .flatten()
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_ascii_uppercase())
        .unwrap_or_else(|| "UNVERIFIABLE".to_string());
    (Some(newest), Some(verdict))
}

fn already_raised(transcript: &Path, report: Option<&Path>, kind: &str, text: &str) -> bool {
    let mark = paths::state().join(format!("done-gate-{kind}-{}", paths::session_id(transcript)));
    let bytes = match report {
        Some(r) => fs::read(r).unwrap_or_default(),
        None => text.as_bytes().to_vec(),
    };
    let digest = paths::sha1_hex(&bytes);
    if let Ok(existing) = fs::read_to_string(&mark) {
        if existing == digest {
            return true;
        }
    }
    if let Some(parent) = mark.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&mark, digest);
    false
}

fn belongs_to_project(progress_file: &Path, cwd: &Path) -> bool {
    let canon_p = paths::resolve_path(progress_file);
    let mut allowed_plan_dirs: Vec<PathBuf> = Vec::new();
    let tpl = env::var("AODD_PLANS").ok().filter(|v| !v.is_empty());
    let mem_dirs = paths::memory_dirs();
    for name in paths::project_names(Some(cwd)) {
        if let Some(ref t) = tpl {
            if t.contains("{project}") {
                allowed_plan_dirs.push(paths::resolve_path(&paths::expand_env_path(
                    &t.replace("{project}", &name),
                )));
            }
        }
        for mem in &mem_dirs {
            allowed_plan_dirs.push(paths::resolve_path(&mem.join(&name).join("plans")));
        }
    }
    allowed_plan_dirs.push(paths::resolve_path(&paths::plans(Some(cwd))));
    if allowed_plan_dirs.iter().any(|d| canon_p.starts_with(d)) {
        return true;
    }
    if mem_dirs
        .iter()
        .any(|m| canon_p.starts_with(paths::resolve_path(m)))
    {
        return false;
    }
    let canon_cwd = paths::resolve_path(cwd);
    let canon_root = paths::resolve_path(&paths::repo_root(Some(cwd)));
    canon_p.starts_with(&canon_cwd) || canon_p.starts_with(&canon_root)
}

pub fn decide(payload: &Value, reports: &Path) -> Option<String> {
    if payload
        .get("stop_hook_active")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let t_str = payload
        .get("transcript_path")
        .or_else(|| payload.get("transcriptPath"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let transcript = Path::new(t_str);
    if !transcript.is_file() {
        return None;
    }
    let (paths_set, _, edited) = scan(transcript);
    let (report, verdict) = audit_report(transcript, reports);
    let audited = report.is_some();
    let medium_session = edited.len() >= MEDIUM_FILES;
    let audit_on = env::var("DONE_GATE_AUDIT").ok().as_deref() != Some("0");

    let cwd_path = payload
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(paths::expand_tilde)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let mut sorted_paths: Vec<PathBuf> = paths_set
        .into_iter()
        .filter(|p| p.is_file() && belongs_to_project(p, &cwd_path))
        .collect();
    sorted_paths.sort();

    let mut open_items = Vec::new();
    for p in &sorted_paths {
        if let Ok(txt) = fs::read_to_string(p) {
            for l in txt.lines() {
                if l.trim_start().starts_with("- [ ]") {
                    open_items.push(format!("{}: {}", p.display(), l.trim()));
                }
            }
        }
    }

    if open_items.is_empty()
        && audited
        && verdict.as_deref() != Some("PASS")
        && audit_on
        && (!sorted_paths.is_empty() || medium_session)
        && !already_raised(transcript, report.as_deref(), "raised", "")
    {
        let v = verdict.unwrap_or_default();
        let r = report.unwrap();
        let suffix = if v == "DISPUTED" {
            " (the other-family auditor found a failure the verifier rejected: the CEO decides)"
        } else {
            ""
        };
        return Some(format!("[done-gate] audit verdict {v}: {}{suffix}", r.display()));
    }

    let items_on = env::var("DONE_GATE_ITEMS").ok().as_deref() != Some("0");

    if open_items.is_empty() {
        if items_on
            && sorted_paths.is_empty()
            && edited.keys().any(|fp| common::is_code_file(fp))
            && !already_raised(transcript, None, "no-progress", "no-progress")
        {
            return Some(
                "[done-gate] code files were edited with no ai-sdlc-task-progress.md touched; create a progress file or state the triage reason (e.g., Logic/Cosmetic).".to_string(),
            );
        }
        return None;
    }

    if !items_on || already_raised(transcript, None, "items", &open_items.join("\n")) {
        return None;
    }

    let shown: Vec<&str> = open_items.iter().take(8).map(String::as_str).collect();
    Some(format!(
        "[done-gate] {} unchecked item(s) in progress files touched this session:\n{}",
        open_items.len(),
        shown.join("\n")
    ))
}

pub fn run() {
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    let reports = paths::reports();
    if let Some(reason) = decide(&payload, &reports) {
        println!("{}", json!({"systemMessage": reason}));
    }
}
