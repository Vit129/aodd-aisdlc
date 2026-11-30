//! `aodd-hooks memory index <memory dir>`: rebuild the generated block of <dir>/INDEX.md from disk.
//! Port of optional/agent-memory/scripts/memory_index.py. Text outside the markers is kept; no model calls.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{files_under, read_lossy};

const START: &str = "<!-- auto:index (memory_index.py) -->";
const END: &str = "<!-- /auto:index -->";
const PROGRESS: [&str; 3] = ["ai-sdlc-task-progress.md", "dev-task-progress.md", "qa-task-progress.md"];

pub fn run(args: &[String]) -> i32 {
    let [dir] = args else {
        eprintln!("usage: aodd-hooks memory index <memory dir>");
        return 1;
    };
    if !Path::new(dir).is_dir() {
        eprintln!("usage: aodd-hooks memory index <memory dir>");
        return 1;
    }
    match rebuild(Path::new(dir)) {
        Ok(idx) => {
            println!("{}", idx.display());
            0
        }
        Err(e) => {
            eprintln!("aodd-hooks memory index: {e}");
            1
        }
    }
}

fn title(file: &Path) -> String {
    read_lossy(file)
        .and_then(|t| t.lines().find(|l| l.starts_with('#')).map(|l| l.trim_start_matches(['#', ' ']).trim().to_string()))
        .map(|t| t.chars().take(80).collect())
        .unwrap_or_default()
}

/// The first unticked box of a progress file, or "" when none is open.
fn next_box(lines: &[&str]) -> String {
    lines
        .iter()
        .find(|l| l.trim_start().starts_with("- [ ]"))
        .map(|l| l.trim().chars().skip(6).collect())
        .unwrap_or_default()
}

fn block(m: &Path) -> String {
    let mut rows = vec!["## Knowledge".to_string(), "| File | Title |".into(), "|---|---|".into()];
    for f in files_under(&m.join("knowledge")).into_iter().filter(|f| f.extension().is_some_and(|e| e == "md")) {
        rows.push(format!("| {} | {} |", rel(&f, m), title(&f)));
    }
    rows.extend(["".into(), "## Plans".into(), "| Plan | Status | Next open box |".into(), "|---|---|---|".into()]);
    for f in files_under(&m.join("plans")).into_iter().filter(|f| f.file_name().and_then(|n| n.to_str()).is_some_and(|n| PROGRESS.contains(&n))) {
        let text = read_lossy(&f).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let box_text = next_box(&lines);
        let status = if lines.iter().any(|l| l.starts_with("Moved to:")) {
            "moved"
        } else if !box_text.is_empty() {
            "open"
        } else {
            "done"
        };
        let next: String = if status == "open" { box_text.chars().take(80).collect() } else { String::new() };
        let plan = f.parent().map(|p| rel(p, m)).unwrap_or_default();
        rows.push(format!("| {plan} | {status} | {next} |"));
    }
    let mut out = vec![START.to_string()];
    out.extend(rows);
    out.push(END.to_string());
    out.join("\n")
}

fn rel(p: &Path, base: &Path) -> String {
    p.strip_prefix(base).map(|r| r.display().to_string()).unwrap_or_else(|_| p.display().to_string())
}

/// Replace the generated block in INDEX.md (or append one). Returns the INDEX.md path.
pub fn rebuild(m: &Path) -> io::Result<PathBuf> {
    let idx = m.join("INDEX.md");
    let old = if idx.is_file() { fs::read_to_string(&idx)? } else { "# Agent Memory Index\n".to_string() };
    let (s, e) = (old.find(START), old.find(END));
    let new = match (s, e) {
        (Some(s), Some(e)) if e > s => format!("{}{}{}", &old[..s], block(m), &old[e + END.len()..]),
        _ => format!("{}\n\n{}\n", old.trim_end(), block(m)),
    };
    fs::write(&idx, new)?;
    Ok(idx)
}
