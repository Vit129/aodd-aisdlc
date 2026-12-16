//! Past-session search: `search` (memory notes + session rows with #ids), `timeline` (rows around one #id) and
//! `get_observations` (full text of chosen #ids), the three-layer session tools of the `memory` MCP server.
//!
//! The session index is an SQLite FTS table `messages_fts(content, timestamp, project, role, session_id)` at
//! `AODD_SESSION_DB` (default `$AODD_STATE/session-search.db`), built by `aodd-hooks memory session-index`. Searching only reads it: `AODD_SESSION_INDEX_CMD`
//! (optional) is run before each search to refresh it from the agents' transcripts. `AODD_HISTORY_DB` (optional)
//! names a cross-agent history DB with `session_fts(agent, repo_name, title, content)`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rusqlite::{params_from_iter, Connection, OpenFlags};
use serde_json::{Map, Value};

use super::notes::R;
use super::{clip, recall};
use crate::paths;

const COLS: &str = "rowid, timestamp, project, role, session_id";

fn db_path() -> PathBuf {
    std::env::var_os("AODD_SESSION_DB").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| paths::state().join("session-search.db"))
}

fn open(p: &Path) -> R<Connection> {
    Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| format!("session index unavailable: {e}"))
}

fn quote(q: &str) -> String {
    format!("\"{}\"", q.replace('"', "\"\""))
}

fn row(r: &rusqlite::Row, text: String) -> rusqlite::Result<String> {
    let (rid, ts, proj, role): (i64, Option<String>, Option<String>, Option<String>) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
    let ts = ts.filter(|t| !t.is_empty()).unwrap_or_else(|| "?".into());
    Ok(format!("#{rid} [{}] {} {}: {text}", clip(&ts, 16), proj.unwrap_or_else(|| "None".into()), role.unwrap_or_else(|| "None".into())))
}

fn refresh_index() {
    let Some(cmd) = std::env::var("AODD_SESSION_INDEX_CMD").ok().filter(|c| !c.trim().is_empty()) else { return };
    let Ok(mut child) = Command::new("sh").args(["-c", &cmd]).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(120) {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
}

fn int(a: &Map<String, Value>, k: &str, d: i64) -> R<i64> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(d),
        Some(v) => v.as_i64().ok_or_else(|| format!("{k} must be an integer")),
    }
}

fn home_tilde(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() => s.replace(&h, "~"),
        _ => s,
    }
}

/// Memory-note layer: knowledge notes for `cwd` plus every vault project's PLAYBOOK, knowledge/ and plans/.
fn memory_layer(query: &str, cwd: &Path, limit: usize) -> Vec<String> {
    let kws = recall::keywords(query, None);
    if kws.is_empty() {
        return Vec::new();
    }
    let mut files = recall::candidates(cwd);
    if let Some(c) = super::vault::central().filter(|c| c.is_dir()) {
        let mut projs: Vec<PathBuf> = std::fs::read_dir(&c).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        projs.sort();
        for p in projs {
            if p.join("PLAYBOOK.md").is_file() {
                files.push(p.join("PLAYBOOK.md"));
            }
            for sub in ["knowledge", "plans"] {
                let mut fs: Vec<PathBuf> = super::files_under(&p.join(sub)).into_iter().filter(|f| f.extension().is_some_and(|x| x == "md")).collect();
                fs.sort_by(|a, b| a.components().cmp(b.components()));
                files.extend(fs);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut hits: Vec<(usize, String)> = Vec::new();
    for path in files {
        if !seen.insert(super::resolve(&path)) {
            continue;
        }
        let playbook = path.file_name().is_some_and(|n| n == "PLAYBOOK.md");
        let secs: Vec<(String, String)> = if playbook {
            super::read_lossy(&path)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.starts_with("| CASE-"))
                .map(|l| (l.split('|').nth(1).unwrap_or("").trim().to_string(), l.to_string()))
                .collect()
        } else {
            recall::sections(&path)
        };
        for (anchor, text) in secs {
            let low = text.to_lowercase();
            let n = kws.iter().filter(|k| low.contains(k.as_str())).count();
            if n < 2 {
                continue;
            }
            let d = if playbook {
                let cols: Vec<&str> = text.split('|').map(str::trim).collect();
                if cols.len() > 4 { format!("{} -> {}", cols[2], cols[3]) } else { text.clone() }
            } else {
                recall::describe(&text, &anchor)
            };
            let a = if anchor.is_empty() { String::new() } else { format!("#{anchor}") };
            hits.push((n, format!("{}{a}: {}", home_tilde(&path), clip(&d, recall::MAX_LINE))));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    hits.into_iter().take(limit).map(|h| h.1).collect()
}

fn history(query: &str, limit: usize) -> Vec<String> {
    let Some(p) = std::env::var_os("AODD_HISTORY_DB").map(PathBuf::from).filter(|p| p.is_file()) else { return Vec::new() };
    let Ok(con) = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Vec::new() };
    let res = (|| -> rusqlite::Result<Vec<String>> {
        let mut st = con.prepare(
            "SELECT agent, repo_name, title, snippet(session_fts, 3, '[', ']', ' … ', 16) FROM session_fts \
             WHERE session_fts MATCH ? ORDER BY rank LIMIT ?",
        )?;
        let rows = st.query_map(rusqlite::params![quote(query), limit as i64], |r| {
            let g = |i| r.get::<_, Option<String>>(i).map(|v| v.unwrap_or_else(|| "None".into()));
            Ok(format!("- {} · {} · {}: {}", g(0)?, g(1)?, clip(&g(2)?, 80), g(3)?))
        })?;
        rows.collect()
    })();
    res.unwrap_or_default()
}

pub fn search(a: &Map<String, Value>) -> R<String> {
    let query = a.get("query").and_then(Value::as_str).unwrap_or("");
    let limit = int(a, "limit", 10)?;
    let cwd = a.get("cwd").and_then(Value::as_str).unwrap_or(".");
    refresh_index();
    let cwd = super::resolve(&super::vault::abspath(Path::new(&shellexpand(cwd))));
    let notes = memory_layer(query, &cwd, limit.max(0) as usize);
    let con = open(&db_path())?;
    let mut st = con
        .prepare(&format!("SELECT {COLS}, snippet(messages_fts, 0, '[', ']', ' … ', 20) FROM messages_fts WHERE messages_fts MATCH ? ORDER BY rank LIMIT ?"))
        .map_err(|e| e.to_string())?;
    let rows: Vec<String> = st
        .query_map(rusqlite::params![quote(query), limit], |r| row(r, r.get::<_, Option<String>>(5)?.unwrap_or_default()))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<_>>()
        .map_err(|e| e.to_string())?;
    let mut out = vec!["## memory notes".to_string()];
    if notes.is_empty() {
        out.push("- (none)".into());
    }
    out.extend(notes.into_iter().map(|n| format!("- {n}")));
    out.push(String::new());
    out.push("## all agents' sessions (cross-agent history)".into());
    out.extend(history(query, limit.max(0) as usize));
    out.push(String::new());
    out.push("## sessions (use timeline/get_observations with #id)".into());
    out.extend(rows);
    Ok(out.join("\n"))
}

fn shellexpand(p: &str) -> String {
    match (p.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(h)) if rest.is_empty() || rest.starts_with('/') => format!("{h}{rest}"),
        _ => p.to_string(),
    }
}

pub fn timeline(a: &Map<String, Value>) -> R<String> {
    let id = a.get("id").and_then(Value::as_i64).ok_or("id must be an integer")?;
    let (before, after) = (int(a, "before", 5)?, int(a, "after", 5)?);
    let con = open(&db_path())?;
    let sid: Option<Option<String>> =
        con.query_row("SELECT session_id FROM messages_fts WHERE rowid = ?", [id], |r| r.get(0)).ok();
    let Some(sid) = sid else { return Ok(format!("no row #{id}")) };
    let mut st = con
        .prepare(&format!("SELECT {COLS}, substr(content, 1, 200) FROM messages_fts WHERE session_id = ? AND rowid BETWEEN ? AND ? ORDER BY rowid"))
        .map_err(|e| e.to_string())?;
    let rows: Vec<String> = st
        .query_map(rusqlite::params![sid, id - before, id + after], |r| row(r, r.get::<_, Option<String>>(5)?.unwrap_or_default().replace('\n', " ")))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<_>>()
        .map_err(|e| e.to_string())?;
    Ok(rows.join("\n"))
}

pub fn get_observations(a: &Map<String, Value>) -> R<String> {
    let ids: Vec<i64> = match a.get("ids") {
        Some(Value::Array(v)) => v.iter().map(|x| x.as_i64().ok_or("ids must be integers")).collect::<Result<_, _>>()?,
        _ => return Err("ids must be a list of integers".into()),
    };
    if ids.is_empty() {
        return Ok("no rows".into());
    }
    let con = open(&db_path())?;
    let marks = vec!["?"; ids.len()].join(",");
    let mut st = con
        .prepare(&format!("SELECT {COLS}, content FROM messages_fts WHERE rowid IN ({marks}) ORDER BY rowid"))
        .map_err(|e| e.to_string())?;
    let rows: Vec<String> = st
        .query_map(params_from_iter(ids.iter()), |r| row(r, r.get::<_, Option<String>>(5)?.unwrap_or_default()))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<_>>()
        .map_err(|e| e.to_string())?;
    Ok(if rows.is_empty() { "no rows".into() } else { rows.join("\n\n") })
}

pub fn call(op: &str, a: &Map<String, Value>) -> Option<R<String>> {
    Some(match op {
        "search" => search(a),
        "timeline" => timeline(a),
        "get_observations" | "get-observations" => get_observations(a),
        _ => return None,
    })
}
