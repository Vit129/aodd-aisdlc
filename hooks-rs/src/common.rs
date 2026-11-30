use fancy_regex::Regex;
use serde_json::Value;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use crate::paths;

static HEREDOC_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<<-?\s*['\x22]?(\w+)['\x22]?.*?\n\1\b").unwrap());
static QUOTED_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:\\.|[^"\\])*"|'[^']*'"#).unwrap());

pub fn read_stdin_json() -> Option<Value> {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        return None;
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return serde_json::from_str("{}").ok();
    }
    serde_json::from_str(trimmed).ok()
}

pub fn unquoted(cmd: &str) -> String {
    let stripped = HEREDOC_STRIP_RE.replace_all(cmd, "");
    QUOTED_STRIP_RE.replace_all(&stripped, "\"\"").into_owned()
}

pub fn run_git(repo: &Path, args: &[&str]) -> String {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn touch_file(p: &Path) {
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::OpenOptions::new().create(true).write(true).open(p);
}

/// True once per (marker_file, sha1(text)): records digest if new/changed.
pub fn first_time_sha1(marker: &Path, text: &str) -> bool {
    let digest = paths::sha1_hex(text.as_bytes());
    if let Ok(existing) = fs::read_to_string(marker) {
        if existing.trim() == digest {
            return false;
        }
    }
    if let Some(parent) = marker.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(marker, digest);
    true
}

/// Minimal POSIX-like shell word splitter matching Python `shlex.split(s, comments=...)` for hook heuristics.
pub fn shlex_split(input: &str, comments: bool) -> Result<Vec<String>, ()> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if in_double {
            if c == '"' {
                in_double = false;
            } else if c == '\\' {
                match chars.peek().copied() {
                    Some(n @ ('"' | '\\' | '$' | '`')) => {
                        chars.next();
                        cur.push(n);
                    }
                    Some('\n') => {
                        chars.next();
                    }
                    _ => cur.push('\\'),
                }
            } else {
                cur.push(c);
            }
            continue;
        }
        if comments && c == '#' && !in_token {
            for nc in chars.by_ref() {
                if nc == '\n' {
                    break;
                }
            }
            continue;
        }
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                if in_token {
                    words.push(std::mem::take(&mut cur));
                    in_token = false;
                }
            }
            '\'' => {
                in_single = true;
                in_token = true;
            }
            '"' => {
                in_double = true;
                in_token = true;
            }
            '\\' => {
                in_token = true;
                if let Some(n) = chars.next() {
                    if n != '\n' {
                        cur.push(n);
                    }
                } else {
                    return Err(());
                }
            }
            _ => {
                in_token = true;
                cur.push(c);
            }
        }
    }
    if in_single || in_double {
        return Err(());
    }
    if in_token {
        words.push(cur);
    }
    Ok(words)
}
