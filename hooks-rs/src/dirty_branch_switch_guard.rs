use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;
use std::path::Path;
use std::sync::LazyLock;

use crate::{common, paths};

const TAG: &str = "dirty-branch-switch-guard (advice, not a block)";
const GENERATED: &str = ":(exclude,glob)**/code-index-out/**";

static SWITCH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bgit\s+(?:-C\s+(?P<c>\S+)\s+)?(checkout|switch)\b(?P<rest>[^;&|\n]*)").unwrap()
});
static STASH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bgit\s+(?:-C\s+\S+\s+)?stash(?:\s+(?:push|save)\b|\s*(?:-q\s*)?(?:&&|;|\|\||$))")
        .unwrap()
});
static WORKTREE_ADD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bgit\s+(?:-C\s+(\S+)\s+)?worktree\s+add\b").unwrap());

fn stashed_before(cmd: &str, pos: usize) -> bool {
    STASH_RE.is_match(&cmd[..pos]).unwrap_or(false)
}

fn switches_branch(rest: &str) -> bool {
    let args: Vec<&str> = rest.split_whitespace().collect();
    if args.iter().any(|&a| matches!(a, "--" | "-p" | "--patch")) {
        return false;
    }
    args.iter()
        .any(|&a| !a.starts_with('-') || matches!(a, "-b" | "-B" | "-c" | "-C"))
}

fn sibling_state(repo: &Path) -> (Vec<String>, Vec<String>) {
    let mut dirty = Vec::new();
    let mut unmerged = Vec::new();
    let base = ["main", "master"].into_iter().find(|b| {
        !common::run_git(repo, &["rev-parse", "--verify", "-q", b])
            .trim()
            .is_empty()
    });
    for line in common::run_git(repo, &["worktree", "list", "--porcelain"]).lines() {
        let Some(wt) = line.strip_prefix("worktree ") else {
            continue;
        };
        let wt_path = Path::new(wt);
        if !common::run_git(
            wt_path,
            &[
                "status",
                "--porcelain",
                "--untracked-files=no",
                "--",
                ".",
                GENERATED,
            ],
        )
        .trim()
        .is_empty()
        {
            dirty.push(wt.to_string());
        }
        let branch = common::run_git(wt_path, &["symbolic-ref", "--short", "-q", "HEAD"])
            .trim()
            .to_string();
        if let Some(b) = base {
            if !branch.is_empty() && branch != b {
                let range = format!("{b}..{branch}");
                let cnt = common::run_git(repo, &["rev-list", "--count", &range]);
                let cnt = cnt.trim();
                if !cnt.is_empty() && cnt != "0" {
                    unmerged.push(branch);
                }
            }
        }
    }
    (dirty, unmerged)
}

pub fn decide(data: &Value) -> Option<String> {
    let ti = data.get("tool_input").unwrap_or(&Value::Null);
    let cwd = data.get("cwd").and_then(Value::as_str).unwrap_or(".");
    let raw_cmd = ti.get("command").and_then(Value::as_str).unwrap_or("");
    let cmd = common::unquoted(raw_cmd);

    if let Ok(Some(caps)) = WORKTREE_ADD_RE.captures(&cmd) {
        let repo_arg = caps.get(1).map(|m| m.as_str()).unwrap_or(".");
        let stashed = stashed_before(&cmd, caps.get(0).unwrap().start());
        let repo_str = if repo_arg == "." { cwd } else { repo_arg };
        let repo_path = paths::expand_tilde(repo_str);
        let (mut dirty, unmerged) = sibling_state(&repo_path);
        if stashed {
            let top = common::run_git(&repo_path, &["rev-parse", "--show-toplevel"]);
            let top = top.trim();
            let here = paths::resolve_path(if top.is_empty() {
                &repo_path
            } else {
                Path::new(top)
            });
            dirty.retain(|d| paths::resolve_path(Path::new(d)) != here);
        }
        if !dirty.is_empty() {
            let shown: Vec<&str> = dirty.iter().take(5).map(String::as_str).collect();
            return Some(format!(
                "{TAG}: uncommitted work in\n{}\n\nCommit it on its own branch first (two tasks, two branches); the new worktree starts from main/baseRef and will not contain it.",
                shown.join("\n")
            ));
        }
        if !unmerged.is_empty() {
            let shown: Vec<&str> = unmerged.iter().take(6).map(String::as_str).collect();
            return Some(format!(
                "Branches with commits not in main: {}. If the new task builds on one of them, merge that branch into the new branch (never into main) and say so in the PR.",
                shown.join(", ")
            ));
        }
        return None;
    }

    let Ok(Some(caps)) = SWITCH_RE.captures(&cmd) else {
        return None;
    };
    let rest = caps.name("rest").map(|m| m.as_str()).unwrap_or("");
    let start = caps.get(0).unwrap().start();
    if !switches_branch(rest) || stashed_before(&cmd, start) {
        return None;
    }
    let repo_arg = caps.name("c").map(|m| m.as_str()).unwrap_or(cwd);
    let repo_path = paths::expand_tilde(repo_arg);
    let out = common::run_git(
        &repo_path,
        &[
            "status",
            "--porcelain",
            "--untracked-files=no",
            "--",
            ".",
            GENERATED,
        ],
    );
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return None;
    }
    let files: Vec<&str> = trimmed.lines().take(8).collect();
    Some(format!(
        "{TAG}: uncommitted work on the current branch:\n{}\n\nCommit it on THIS branch first (two tasks, two branches). If the next task builds on it, branch from here or merge this branch into the new one; if independent, branch from main.",
        files.join("\n")
    ))
}

pub fn run_payload(data: &Value) -> Option<String> {
    if env::var("BRANCH_SWITCH_GUARD").ok().as_deref() == Some("0") {
        return None;
    }
    let ctx = decide(data)?;
    let sid = data.get("session_id").and_then(Value::as_str)?;
    if sid.is_empty() {
        return None;
    }
    let marker = paths::state()
        .join("dirty-branch-switch-guard")
        .join(paths::sanitize_id(sid));
    common::first_time_sha1(&marker, &ctx).then_some(ctx)
}

pub fn run() {
    let Some(data) = common::read_stdin_json() else {
        return;
    };
    if let Some(ctx) = run_payload(&data) {
        println!(
            "{}",
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "additionalContext": ctx
                }
            })
        );
    }
}
