use fancy_regex::Regex;
use serde_json::{Value, json};
use std::env;
use std::sync::LazyLock;

use crate::common;

static BASH_WRITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?<![<>&])\d*>{1,2}(?!&|\s*/dev/null)|\bsed\s+(-\w*\s+)*-i|\bperl\s+-\w*i|\b(rm|mv|cp|tee|touch|mkdir|rmdir|chmod|ln|truncate|dd)\b|\bgit\s+(-\S*(\s+[^\s;&|-]\S*)?\s+)*(commit|push|add|reset|checkout|switch|merge|rebase|restore|clean|cherry-pick|revert|am|apply|update-ref|worktree\s+(add|remove)|stash(?!\s+(list|show)\b))\b|\bgit\s+(-\S*(\s+[^\s;&|-]\S*)?\s+)*tag\s+(?!-v\b|--verify\b|-l\b|--list\b|-n\b|--contains\b|--points-at\b)[^\s;&|]|\bgh\s+(pr|issue)\s+(create|merge|edit|comment|close)\b",
    )
    .unwrap()
});

// Arguments of a search command are words to look for, not commands. Redirects and `$(` end the match.
static SEARCH_ARGS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(^|[;&|(\n'"]\s*)(grep|egrep|fgrep|rg|git\s+grep)\b[^;&|()<>$`\n']*"#).unwrap()
});
static FD_REDIRECT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d*>&\d|\d*>\s*/dev/null").unwrap());
static BRANCH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\bgit\s+(?:-\S*(?:\s+[^\s;&|-]\S*)?\s+)*branch\b([^;&|()<>`\n]*)"#).unwrap()
});

/// `git branch` creates, moves or deletes unless every argument only lists.
fn changes_branches(cmd: &str) -> bool {
    BRANCH_RE.captures_iter(cmd).filter_map(|c| c.ok()).any(|c| {
        // quotes belong to the argument or to the `bash -c` script around it
        let args: Vec<&str> = c
            .get(1)
            .map_or("", |m| m.as_str())
            .split_whitespace()
            .filter(|a| !matches!(*a, "'" | "\""))
            .map(|a| a.trim_matches(['\'', '"']))
            .collect();
        let mutates = args.iter().any(|a| {
            (a.starts_with('-') && !a.starts_with("--") && a.contains(['d', 'D', 'm', 'M', 'c', 'C', 'f', 'u']))
                || ["--delete", "--move", "--copy", "--force", "--set-upstream-to", "--unset-upstream", "--edit-description", "--track"]
                    .iter()
                    .any(|f| a.starts_with(f))
        });
        if mutates {
            return true;
        }
        let lists = args.iter().any(|a| {
            matches!(*a, "-l" | "-a" | "-r" | "--list" | "--all" | "--remotes" | "--show-current")
                || ["--contains", "--no-contains", "--merged", "--no-merged", "--points-at"]
                    .iter()
                    .any(|f| a.starts_with(f))
        });
        if lists {
            return false;
        }
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            if matches!(*a, "--sort" | "--format") {
                rest.next();
            } else if !a.starts_with('-') {
                return true;
            }
        }
        false
    })
}

fn writes(text: &str) -> bool {
    let text = FD_REDIRECT_RE.replace_all(text, " ");
    let text = SEARCH_ARGS_RE.replace_all(&text, "${1}${2}");
    BASH_WRITE_RE.is_match(&text).unwrap_or(false) || changes_branches(&text)
}

// `sh -c '...'` (also after `--login`, `-o errexit`) hides its script inside quotes, which `unquoted` strips; check the raw text then.
static SHELL_C_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(sh|bash|zsh|dash)\s+(-[\w-]+(\s+[^\s-]\S*)?\s+)*-\w*c\b|\beval\b").unwrap());

fn is_write_tool(tool: &str) -> bool {
    matches!(
        tool,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch"
    )
}

pub fn decide(payload: &Value) -> Option<String> {
    if env::var("AODD_AUDITOR").ok().as_deref() != Some("1") {
        return None;
    }
    let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
    if is_write_tool(tool) {
        return Some(format!("auditor is read-only: {tool} denied"));
    }
    if tool == "Bash" {
        let cmd = payload
            .get("tool_input")
            .and_then(|v| v.get("command"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let clean = common::unquoted(cmd);
        let hidden_script = SHELL_C_RE.is_match(&clean).unwrap_or(false);
        // shortcut: interpreters (`python -c`, `node -e`) can still write; a regex cannot police them,
        // so the auditor's permission settings are the real boundary there.
        if writes(&clean) || (hidden_script && writes(cmd))
        {
            return Some(
                "auditor is read-only: this command writes files or git history. Run read-only checks only."
                    .to_string(),
            );
        }
    }
    None
}

pub fn run() {
    let Some(payload) = common::read_stdin_json() else {
        return;
    };
    if let Some(reason) = decide(&payload) {
        let out = json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason
            }
        });
        println!("{out}");
    }
}
