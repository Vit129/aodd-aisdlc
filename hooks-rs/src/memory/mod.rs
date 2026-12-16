//! Port of the optional `memory` module: `aodd-hooks memory <recall|write-scan|session-start|index|unified-memory-guard|project-memory|resolve|notes|mcp>`.
//! Replaces the retired optional/memory/hooks/*.py and scripts/memory_index.py.

pub mod unified_memory_guard;
pub mod index;
pub mod mcp;
pub mod notes;
pub mod wiki;
pub mod session;
pub mod session_index;
pub mod graph;
pub mod code_search;
pub mod recall;
pub mod project_memory;
pub mod session_start;
pub mod vault;
pub mod write_scan;

#[cfg(test)]
mod tests;

use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("recall") => recall::run(),
        Some("write-scan") => write_scan::run(),
        Some("session-start") => session_start::run(),
        Some("index") => index::run(&args[1..]),
        // agent-memory-guard: deprecated alias of unified-memory-guard (renamed 2026-12-01); silent, drop one release later.
        Some("unified-memory-guard" | "agent-memory-guard") => unified_memory_guard::run(),
        Some("project-memory") => project_memory::run(&args[1..]),
        Some("resolve") => vault::cli_resolve(&args[1..]),
        Some("notes") => notes::run(&args[1..]),
        Some("mcp") => mcp::run(&args[1..]),
        Some("session-index") => session_index::run(&args[1..]),
        Some("graph") => graph::run_graph(&args[1..]),
        Some("backlinks") => graph::run_backlinks(&args[1..]),
        _ => {
            eprintln!("usage: aodd-hooks memory <recall|write-scan|session-start|index|unified-memory-guard|project-memory|resolve|notes|mcp|session-index|graph|backlinks> [memory dir]");
            1
        }
    }
}

/// Hook payload from stdin. None when stdin is empty or not JSON (the Python `json.load` raised there).
pub fn stdin_json() -> Option<Value> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).ok()?;
    serde_json::from_str(&input).ok()
}

/// A Python `json.dumps` string literal, so hook output is byte-identical to the .py hooks.
/// `ascii` = `ensure_ascii`: escape everything outside printable ASCII as `\uXXXX`.
pub fn py_str(s: &str, ascii: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            c if !ascii && (c as u32) >= 0x20 => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{:04x}", u);
                }
            }
        }
    }
    out.push('"');
    out
}

/// Python `Path.resolve()` (strict=False): canonicalize the longest existing ancestor and keep the rest.
/// Kept local to the module so core hooks keep their own `paths::resolve_path`.
pub fn resolve(p: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(p) {
        return c;
    }
    match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) => resolve(parent).join(name),
        _ => p.to_path_buf(),
    }
}

/// Every file under `dir` (recursive), sorted. Directories are not returned.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Files under `dir` whose file name satisfies `pred`, sorted.
pub fn named_files(dir: &Path, pred: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    files_under(dir)
        .into_iter()
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(&pred))
        .collect()
}

/// File text, invalid UTF-8 replaced (Python `errors="ignore"` in spirit).
pub fn read_lossy(p: &Path) -> Option<String> {
    fs::read(p).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Length in code points, as Python `len(str)` counts.
pub fn clen(s: &str) -> usize {
    s.chars().count()
}

/// First `n` code points, as Python `s[:n]`.
pub fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn is_md(name: &str) -> bool {
    name.ends_with(".md")
}
