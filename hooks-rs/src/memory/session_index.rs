//! `aodd-hooks memory session-index [--rebuild | --archive-quarterly] [--db PATH] [--company DIRS] [--company-agents A,B]`:
//! incrementally index agent session transcripts into the SQLite FTS5 table that `search` / `timeline` read.
//!
//! Sources under `$HOME`: Claude (`.claude/projects/**/*.jsonl`), Codex (`.codex/sessions/**/*.jsonl`), Antigravity
//! (`.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl`) and VS Code chat
//! (`Library/Application Support/Code*/User/workspaceStorage/*/chatSessions/*.json*`). User and assistant text turns
//! are indexed, plus one compact "tool" row per tool call (name + file/command/pattern, with the agent's last words
//! as its reason); no raw tool output, no model calls. `<private>...</private>` spans are stripped.
//!
//! Company sessions are never indexed, and any already stored (in the DB and its archive shards) are purged on every
//! run: a cwd under a Company root (`--company` or `AODD_COMPANY_ROOTS`), a Claude project folder named after one,
//! or a project row of a Company agent (`--company-agents` or `AODD_COMPANY_AGENTS`).
//!
//! The DB is `--db`, else `AODD_SESSION_DB`, else `$AODD_STATE/session-search.db`; archive shards sit in `archives/`
//! beside it. `indexed_files(path, mtime, size, bytes_indexed)` lets a run resume each file where the last one stopped.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use fancy_regex::Regex;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use super::clip;
use crate::paths;

const OBS_KEYS: [&str; 9] = ["file_path", "path", "command", "pattern", "url", "query", "description", "skill", "prompt"];
const INSERT: &str = "INSERT INTO messages_fts (content, session_id, project, role, timestamp, cwd) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";

/// JSON value that keeps object keys in file order (Antigravity tool args are read by position, like a Python dict).
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<J, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = J;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON")
            }
            fn visit_unit<E: de::Error>(self) -> Result<J, E> {
                Ok(J::Null)
            }
            fn visit_bool<E: de::Error>(self, b: bool) -> Result<J, E> {
                Ok(J::Bool(b))
            }
            fn visit_i64<E: de::Error>(self, n: i64) -> Result<J, E> {
                Ok(J::Int(n))
            }
            fn visit_u64<E: de::Error>(self, n: u64) -> Result<J, E> {
                Ok(i64::try_from(n).map_or(J::Float(n as f64), J::Int))
            }
            fn visit_f64<E: de::Error>(self, n: f64) -> Result<J, E> {
                Ok(J::Float(n))
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<J, E> {
                Ok(J::Str(s.to_owned()))
            }
            fn visit_string<E: de::Error>(self, s: String) -> Result<J, E> {
                Ok(J::Str(s))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<J, A::Error> {
                let mut v = Vec::new();
                while let Some(x) = a.next_element()? {
                    v.push(x);
                }
                Ok(J::Arr(v))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<J, A::Error> {
                let mut v: Vec<(String, J)> = Vec::new();
                while let Some((k, x)) = a.next_entry::<String, J>()? {
                    match v.iter_mut().find(|(kk, _)| *kk == k) {
                        Some(slot) => slot.1 = x, // duplicate key: last wins, first position kept (as a Python dict)
                        None => v.push((k, x)),
                    }
                }
                Ok(J::Obj(v))
            }
        }
        d.deserialize_any(V)
    }
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(v) => v.iter().find(|(kk, _)| kk == k).map(|(_, x)| x),
            _ => None,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Int(n) => *n != 0,
            J::Float(f) => *f != 0.0,
            J::Str(s) => !s.is_empty(),
            J::Arr(v) => !v.is_empty(),
            J::Obj(v) => !v.is_empty(),
        }
    }
    fn as_str(&self) -> Option<&str> {
        if let J::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
}

/// Python `str(x)`.
pub fn py_str(x: &J) -> String {
    match x {
        J::Str(s) => s.clone(),
        _ => py_repr(x),
    }
}

fn py_float(f: f64) -> String {
    if f.is_nan() {
        "nan".into()
    } else if f.is_infinite() {
        if f > 0.0 { "inf".into() } else { "-inf".into() }
    } else if f.fract() == 0.0 && f.abs() < 1e16 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

/// Python `repr(x)` for JSON-shaped values.
pub fn py_repr(x: &J) -> String {
    match x {
        J::Null => "None".into(),
        J::Bool(b) => if *b { "True" } else { "False" }.into(),
        J::Int(n) => n.to_string(),
        J::Float(f) => py_float(*f),
        J::Str(s) => {
            let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            let mut o = String::from(q);
            for c in s.chars() {
                match c {
                    '\\' => o.push_str("\\\\"),
                    '\n' => o.push_str("\\n"),
                    '\r' => o.push_str("\\r"),
                    '\t' => o.push_str("\\t"),
                    c if c == q => {
                        o.push('\\');
                        o.push(c);
                    }
                    c if c.is_control() => {
                        let n = c as u32;
                        o.push_str(&if n < 0x100 { format!("\\x{n:02x}") } else if n < 0x10000 { format!("\\u{n:04x}") } else { format!("\\U{n:08x}") });
                    }
                    c => o.push(c),
                }
            }
            o.push(q);
            o
        }
        J::Arr(v) => format!("[{}]", v.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        J::Obj(v) => format!("{{{}}}", v.iter().map(|(k, x)| format!("{}: {}", py_repr(&J::Str(k.clone())), py_repr(x))).collect::<Vec<_>>().join(", ")),
    }
}

/// Python `str.strip(chars)` for a set of ASCII chars.
fn strip_chars<'a>(s: &'a str, chars: &[char]) -> &'a str {
    s.trim_matches(|c| chars.contains(&c))
}

/// `urllib.parse.unquote`: percent-decode, invalid UTF-8 replaced.
pub fn unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_owned();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn with_why(obs: String, why: &str) -> String {
    let why = clip(&why.split_whitespace().collect::<Vec<_>>().join(" "), 240);
    if why.is_empty() {
        obs
    } else {
        format!("{obs} — why: {why}")
    }
}

/// Which sessions are Company and must never be stored.
pub struct Company {
    roots: Vec<PathBuf>,
    slugs: Vec<String>,
    agents: Vec<String>,
}

/// A Claude Code project folder name: the path with `/` and `.` turned into `-`.
fn slugify(p: &Path) -> String {
    p.to_string_lossy().replace(['/', '.'], "-")
}

impl Company {
    pub fn new(roots: Vec<PathBuf>, agents: Vec<String>) -> Self {
        let slugs = roots.iter().map(|r| slugify(r)).collect();
        Company { roots, slugs, agents }
    }
    fn from_env() -> (Vec<PathBuf>, Vec<String>) {
        let roots = std::env::var_os("AODD_COMPANY_ROOTS")
            .filter(|v| !v.is_empty())
            .map(|raw| std::env::split_paths(&raw).map(|p| paths::expand_tilde(&p.to_string_lossy())).collect())
            .unwrap_or_default();
        let agents = std::env::var("AODD_COMPANY_AGENTS").map(|v| split_list(&v)).unwrap_or_default();
        (roots, agents)
    }
    pub fn cwd(&self, cwd: &str) -> bool {
        if cwd.is_empty() {
            return false;
        }
        let p = paths::expand_tilde(cwd);
        self.roots.iter().any(|r| p.starts_with(r))
    }
    pub fn slug(&self, slug: &str) -> bool {
        !slug.is_empty() && self.slugs.iter().any(|s| slug == s || slug.starts_with(&format!("{s}-")))
    }
    pub fn row(&self, cwd: &str, project: &str) -> bool {
        self.cwd(cwd) || self.slug(project) || self.agents.iter().any(|a| project.starts_with(&format!("{a}:")))
    }
}

fn split_list(v: &str) -> Vec<String> {
    v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

/// One row to store: (text, role, session_id, timestamp, cwd).
type Row = (String, String, J, J, String);

/// Lines of a file with the byte offset just past each (Python `readline` + `tell`); the last line may lack `\n`.
fn lines(data: &[u8]) -> impl Iterator<Item = (&[u8], usize)> {
    let mut start = 0;
    std::iter::from_fn(move || {
        if start >= data.len() {
            return None;
        }
        let end = data[start..].iter().position(|&b| b == b'\n').map_or(data.len(), |i| start + i + 1);
        let line = &data[start..end];
        start = end;
        Some((line, end))
    })
}

fn parse(line: &[u8]) -> Option<J> {
    serde_json::from_slice::<J>(line).ok()
}

fn private_re() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<private>.*?</private>").expect("private regex"))
}

fn strip_private(text: &str) -> String {
    private_re().replace_all(text, "[private]").into_owned()
}

fn sql_value(x: &J) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    match x {
        J::Null => V::Null,
        J::Bool(b) => V::Integer(i64::from(*b)),
        J::Int(n) => V::Integer(*n),
        J::Float(f) => V::Real(*f),
        J::Str(s) => V::Text(s.clone()),
        other => V::Text(py_str(other)),
    }
}

fn mtime(meta: &fs::Metadata) -> f64 {
    // Same arithmetic as CPython's st_mtime, so an index written by the Python indexer keeps matching.
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs() as f64 + d.subsec_nanos() as f64 * 1e-9)
}

fn ensure_schema(con: &Connection) -> rusqlite::Result<()> {
    con.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
            content, session_id UNINDEXED, project UNINDEXED,
            role UNINDEXED, timestamp UNINDEXED, cwd UNINDEXED
        );
        CREATE TABLE IF NOT EXISTS indexed_files (
            path TEXT PRIMARY KEY, mtime REAL NOT NULL,
            size INTEGER NOT NULL, bytes_indexed INTEGER NOT NULL
        );",
    )
}

/// Claude Code: text of a user/assistant message (a string, or its text blocks joined).
fn extract_text(entry: &J) -> Option<String> {
    let msg = entry.get("message")?;
    match msg.get("content")? {
        J::Str(s) => Some(s.trim().to_owned()).filter(|t| !t.is_empty()),
        J::Arr(blocks) => {
            let parts: Vec<String> = blocks
                .iter()
                .filter(|b| b.get("type").and_then(J::as_str) == Some("text"))
                .map(|b| b.get("text").map_or(String::new(), py_str).trim().to_owned())
                .filter(|p| !p.is_empty())
                .collect();
            (!parts.is_empty()).then(|| parts.join("\n"))
        }
        _ => None,
    }
}

fn tool_observations(entry: &J) -> Vec<String> {
    let Some(J::Arr(content)) = entry.get("message").and_then(|m| m.get("content")) else { return vec![] };
    content
        .iter()
        .filter(|b| b.get("type").and_then(J::as_str) == Some("tool_use"))
        .map(|b| {
            let inp = b.get("input").filter(|i| matches!(i, J::Obj(_)));
            let detail = OBS_KEYS.iter().find_map(|k| inp.and_then(|i| i.get(k)).filter(|v| v.truthy()).map(py_str)).unwrap_or_default();
            let name = b.get("name").map_or("?".into(), py_str);
            format!("{name}: {}", clip(&detail, 300)).trim().to_owned()
        })
        .collect()
}

fn index_claude(con: &Connection, co: &Company, data: &[u8], project: &str, resume: usize) -> rusqlite::Result<usize> {
    let (mut added, mut why) = (0, String::new());
    let mut st = con.prepare_cached(INSERT)?;
    for (raw, pos) in lines(data) {
        let Some(entry) = parse(raw) else { continue };
        let kind = entry.get("type").and_then(J::as_str).unwrap_or("");
        if kind != "user" && kind != "assistant" {
            continue;
        }
        let cwd = entry.get("cwd").map_or(String::new(), py_str);
        if co.cwd(&cwd) {
            continue; // before `why` changes, so Company text never becomes a personal row's reason
        }
        let role = match entry.get("message").and_then(|m| m.get("role")) {
            Some(r) => py_str(r),
            None => kind.to_owned(),
        };
        let text = extract_text(&entry);
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some(t) = &text {
            if t.chars().count() >= 4 {
                rows.push((t.clone(), role.clone()));
            }
            if role == "assistant" {
                why = t.clone();
            }
        }
        rows.extend(tool_observations(&entry).into_iter().map(|o| (with_why(o, &why), "tool".to_owned())));
        if pos > resume {
            for (content, r) in rows {
                st.execute(params![
                    strip_private(&content),
                    sql_value(entry.get("sessionId").unwrap_or(&J::Str(String::new()))),
                    project,
                    r,
                    sql_value(entry.get("timestamp").unwrap_or(&J::Str(String::new()))),
                    sql_value(entry.get("cwd").unwrap_or(&J::Str(String::new()))),
                ])?;
                added += 1;
            }
        }
    }
    Ok(added)
}

fn codex_rows(path: &Path, data: &[u8], resume: usize) -> Vec<Row> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let n = stem.chars().count();
    let mut sid = J::Str(stem.chars().skip(n.saturating_sub(36)).collect());
    let (mut cwd, mut why, mut rows) = (String::new(), String::new(), Vec::new());
    for (raw, pos) in lines(data) {
        let Some(e) = parse(raw) else { continue };
        let p = e.get("payload").filter(|p| p.truthy()).cloned().unwrap_or(J::Obj(vec![]));
        let ts = e.get("timestamp").cloned().unwrap_or(J::Str(String::new()));
        let kind = e.get("type").and_then(J::as_str);
        if kind == Some("session_meta") {
            if let Some(id) = p.get("id") {
                sid = id.clone();
            }
            cwd = p.get("cwd").map_or(String::new(), py_str);
        }
        if kind != Some("response_item") {
            continue;
        }
        let ptype = p.get("type").and_then(J::as_str);
        let prole = p.get("role").and_then(J::as_str);
        let mut row = None;
        if ptype == Some("message") && matches!(prole, Some("user" | "assistant")) {
            let text = match p.get("content") {
                Some(J::Arr(cs)) => cs.iter().filter(|c| matches!(c, J::Obj(_))).map(|c| c.get("text").map_or(String::new(), py_str)).collect::<Vec<_>>().join("\n"),
                _ => String::new(),
            };
            let text = text.trim().to_owned();
            if !text.is_empty() && !text.starts_with("# AGENTS.md") && !text.starts_with('<') {
                if prole == Some("assistant") {
                    why = text.clone();
                }
                row = Some((text, prole.unwrap_or_default().to_owned()));
            }
        } else if matches!(ptype, Some("function_call" | "custom_tool_call")) {
            let raw_args = p.get("arguments").filter(|a| a.truthy()).map_or("{}".to_owned(), py_str);
            let args = serde_json::from_str::<J>(&raw_args).ok().filter(|a| matches!(a, J::Obj(_))).unwrap_or(J::Obj(vec![]));
            let detail = [args.get("cmd"), args.get("path"), p.get("input")].into_iter().flatten().find(|v| v.truthy()).map_or(String::new(), py_str);
            let name = p.get("name").map_or("?".into(), py_str);
            row = Some((with_why(format!("{name}: {}", clip(&detail, 300)), &why), "tool".to_owned()));
        }
        if let Some((t, r)) = row {
            if pos > resume {
                rows.push((t, r, sid.clone(), ts, cwd.clone()));
            }
        }
    }
    rows
}

fn agy_rows(data: &[u8], sid: &str, cwd: &str, resume: usize) -> Vec<Row> {
    let (mut why, mut rows) = (String::new(), Vec::new());
    for (raw, pos) in lines(data) {
        let Some(e) = parse(raw) else { continue };
        let ts = e.get("created_at").cloned().unwrap_or(J::Str(String::new()));
        let kind = e.get("type").and_then(J::as_str);
        let text = e.get("content").filter(|c| c.truthy()).map_or(String::new(), py_str).trim().to_owned();
        let mut out: Vec<(String, String)> = Vec::new();
        if kind == Some("USER_INPUT") && !text.is_empty() {
            out.push((text.replace("<USER_REQUEST>", "").replace("</USER_REQUEST>", "").trim().to_owned(), "user".into()));
        } else if kind == Some("PLANNER_RESPONSE") {
            if !text.is_empty() {
                why = text.clone();
                out.push((text, "assistant".into()));
            }
            if let Some(J::Arr(calls)) = e.get("tool_calls").filter(|c| c.truthy()) {
                for c in calls {
                    let empty = J::Obj(vec![]);
                    let args = c.get("args").filter(|a| matches!(a, J::Obj(_))).unwrap_or(&empty);
                    let reason = [args.get("toolSummary"), args.get("toolAction")].into_iter().flatten().find(|v| v.truthy()).map_or(String::new(), py_str);
                    let reason = strip_chars(&reason, &['"']).to_owned();
                    let detail = match args {
                        J::Obj(kv) => kv.iter().find(|(k, _)| k != "toolSummary" && k != "toolAction").map_or(String::new(), |(_, v)| strip_chars(&py_str(v), &['"']).to_owned()),
                        _ => String::new(),
                    };
                    let name = c.get("name").map_or("?".into(), py_str);
                    let because = if reason.is_empty() { why.clone() } else { reason };
                    out.push((with_why(format!("{name}: {}", clip(&detail, 300)), &because), "tool".into()));
                }
            }
        }
        if pos > resume {
            rows.extend(out.into_iter().map(|(t, r)| (t, r, J::Str(sid.to_owned()), ts.clone(), cwd.to_owned())));
        }
    }
    rows
}

/// Antigravity conversation id → workspace folder, from its read-only summaries DB.
fn agy_projects(agy_home: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let db = agy_home.join("conversation_summaries.db");
    let Ok(con) = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return out };
    let Ok(mut st) = con.prepare("SELECT conversation_id, workspace_uris FROM conversation_summaries") else { return out };
    let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))) else { return out };
    for (cid, uris) in rows.flatten() {
        let first = uris.and_then(|u| serde_json::from_str::<J>(&u).ok()).and_then(|j| match j {
            J::Arr(v) => v.into_iter().next(),
            _ => None,
        });
        if let Some(J::Str(u)) = first {
            out.insert(cid, unquote(u.strip_prefix("file://").unwrap_or(&u)));
        }
    }
    out
}

/// VS Code chat session: `.json` is the session object; `.jsonl` is a patch log (0 = snapshot, 1 = set at path, 2 = append).
fn vscode_state(path: &Path) -> Option<J> {
    let text = fs::read_to_string(path).ok()?;
    if path.extension().is_some_and(|e| e == "json") {
        return serde_json::from_str(&text).ok();
    }
    let mut state = J::Obj(vec![]);
    for line in text.lines() {
        let e: J = serde_json::from_str(line).ok()?;
        let kind = match e.get("kind") {
            Some(J::Int(n)) => *n,
            _ => -1,
        };
        if kind == 0 {
            state = e.get("v")?.clone();
            continue;
        }
        let keys: Vec<J> = match e.get("k") {
            Some(J::Arr(v)) if !v.is_empty() => v.clone(),
            _ => vec![J::Null],
        };
        let (last, parents) = keys.split_last()?;
        let mut node = &mut state;
        for k in parents {
            node = child(node, k)?;
        }
        let v = e.get("v").cloned().unwrap_or(J::Null);
        match kind {
            1 => set(node, last, v)?,
            2 => {
                let J::Arr(items) = v else { return None };
                let slot = match node {
                    J::Obj(_) => {
                        if child(node, last).is_none() {
                            set(node, last, J::Arr(vec![]))?;
                        }
                        child(node, last)?
                    }
                    _ => child(node, last)?,
                };
                let J::Arr(list) = slot else { return None };
                list.extend(items);
            }
            _ => {}
        }
    }
    Some(state)
}

fn child<'a>(node: &'a mut J, k: &J) -> Option<&'a mut J> {
    match (node, k) {
        (J::Obj(kv), J::Str(s)) => kv.iter_mut().find(|(kk, _)| kk == s).map(|(_, v)| v),
        (J::Arr(v), J::Int(i)) => {
            let n = v.len() as i64;
            let i = if *i < 0 { n + i } else { *i };
            v.get_mut(usize::try_from(i).ok()?)
        }
        _ => None,
    }
}

fn set(node: &mut J, k: &J, v: J) -> Option<()> {
    match (node, k) {
        (J::Obj(kv), J::Str(s)) => {
            match kv.iter_mut().find(|(kk, _)| kk == s) {
                Some(slot) => slot.1 = v,
                None => kv.push((s.clone(), v)),
            }
            Some(())
        }
        (node @ J::Arr(_), k) => {
            *child(node, k)? = v;
            Some(())
        }
        _ => None,
    }
}

/// `datetime.fromtimestamp(ms / 1000, timezone.utc).isoformat()`.
fn iso_ms(ms: f64) -> String {
    let micros = (ms * 1000.0).round() as i64;
    let secs = micros.div_euclid(1_000_000);
    let us = micros.rem_euclid(1_000_000) as u32;
    let Some(dt) = chrono::DateTime::from_timestamp(secs, us * 1000) else { return String::new() };
    if us == 0 {
        dt.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
    } else {
        dt.format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string()
    }
}

fn vscode_rows(path: &Path) -> Vec<Row> {
    let Some(st) = vscode_state(path) else { return vec![] };
    let ws = path.parent().and_then(Path::parent).map(|d| d.join("workspace.json"));
    let Some(ws) = ws.and_then(|w| fs::read_to_string(w).ok()).and_then(|t| serde_json::from_str::<J>(&t).ok()) else { return vec![] };
    let folder = ws.get("folder").map_or(String::new(), py_str);
    let cwd = unquote(folder.strip_prefix("file://").unwrap_or(&folder));
    let sid = match st.get("sessionId") {
        Some(s) => s.clone(),
        None => J::Str(path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()),
    };
    let mut rows: Vec<Row> = Vec::new();
    let Some(J::Arr(requests)) = st.get("requests").filter(|r| r.truthy()) else { return rows };
    for r in requests {
        let ms = match r.get("timestamp").filter(|t| t.truthy()) {
            Some(J::Int(n)) => *n as f64,
            Some(J::Float(f)) => *f,
            _ => 0.0,
        };
        let ts = J::Str(iso_ms(ms));
        let user = r.get("message").filter(|m| m.truthy()).and_then(|m| m.get("text")).filter(|t| t.truthy()).map_or(String::new(), py_str);
        let user = user.trim();
        if !user.is_empty() {
            rows.push((user.to_owned(), "user".into(), sid.clone(), ts.clone(), cwd.clone()));
        }
        let (mut why, mut buf) = (String::new(), Vec::<String>::new());
        let flush = |buf: &mut Vec<String>, why: &mut String, rows: &mut Vec<Row>| {
            let text = buf.concat().replace("```", "").trim().to_owned();
            buf.clear();
            if !text.is_empty() {
                *why = text.clone();
                rows.push((text, "assistant".into(), sid.clone(), ts.clone(), cwd.clone()));
            }
        };
        if let Some(J::Arr(parts)) = r.get("response").filter(|x| x.truthy()) {
            for part in parts {
                if !matches!(part, J::Obj(_)) {
                    continue;
                }
                let kind = match part.get("kind") {
                    None | Some(J::Null) => "markdownContent",
                    Some(J::Str(k)) => k.as_str(),
                    Some(_) => "",
                };
                match kind {
                    "markdownContent" => {
                        let v = part.get("value").map_or(String::new(), py_str);
                        match buf.last_mut() {
                            Some(prev) if v.starts_with(prev.as_str()) => *prev = v, // a streamed snapshot repeats the previous fragment
                            _ => buf.push(v),
                        }
                    }
                    "inlineReference" => {
                        let rf = part.get("inlineReference").filter(|x| x.truthy()).unwrap_or(&J::Null);
                        buf.push(match rf {
                            J::Obj(_) => [rf.get("fsPath"), rf.get("name")].into_iter().flatten().find(|v| v.truthy()).map_or(String::new(), py_str),
                            _ => String::new(),
                        });
                    }
                    "toolInvocationSerialized" => {
                        flush(&mut buf, &mut why, &mut rows);
                        let msg = [part.get("pastTenseMessage"), part.get("invocationMessage")].into_iter().flatten().find(|v| v.truthy()).cloned().unwrap_or(J::Obj(vec![]));
                        let text = match &msg {
                            J::Obj(_) => msg.get("value").map_or(String::new(), py_str),
                            other => py_str(other),
                        };
                        let tool = part.get("toolId").map_or("tool".into(), py_str);
                        rows.push((with_why(format!("{tool}: {}", clip(&text, 300)), &why), "tool".into(), sid.clone(), ts.clone(), cwd.clone()));
                    }
                    _ => {}
                }
            }
        }
        flush(&mut buf, &mut why, &mut rows);
    }
    rows
}

fn insert_rows(con: &Connection, co: &Company, rows: &[Row], agent: &str) -> rusqlite::Result<()> {
    let mut st = con.prepare_cached(INSERT)?;
    for (text, role, sid, ts, cwd) in rows {
        if co.cwd(cwd) {
            continue;
        }
        let base = if cwd.is_empty() { "?" } else { cwd.as_str() };
        let name = Path::new(base).components().filter(|c| matches!(c, Component::Normal(_))).last().map_or(String::new(), |c| c.as_os_str().to_string_lossy().into_owned());
        st.execute(params![strip_private(text), sql_value(sid), format!("{agent}:{name}"), role, sql_value(ts), cwd])?;
    }
    Ok(())
}

fn purge(con: &Connection, co: &Company, schema: &str) -> rusqlite::Result<usize> {
    let ids: Vec<i64> = {
        let mut st = con.prepare(&format!("SELECT rowid, cwd, project FROM {schema}.messages_fts"))?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))?;
        rows.flatten().filter(|(_, c, p)| co.row(c.as_deref().unwrap_or(""), p.as_deref().unwrap_or(""))).map(|(id, _, _)| id).collect()
    };
    let mut st = con.prepare(&format!("DELETE FROM {schema}.messages_fts WHERE rowid = ?1"))?;
    for id in &ids {
        st.execute([id])?;
    }
    Ok(ids.len())
}

fn sorted_glob(pattern: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = glob::glob(&pattern.to_string_lossy()).map(|g| g.flatten().filter(|p| p.is_file()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn quarter_bounds(year: i32, q: i32) -> (String, String) {
    let start_m = (q - 1) * 3 + 1;
    let (ey, em) = if q < 4 { (year, start_m + 3) } else { (year + 1, 1) };
    (format!("{year:04}-{start_m:02}-01"), format!("{ey:04}-{em:02}-01"))
}

fn archive_quarterly(con: &Connection, db: &Path, archives: &Path) -> Result<Vec<(String, i64)>, String> {
    let e = |x: rusqlite::Error| x.to_string();
    fs::create_dir_all(archives).map_err(|x| x.to_string())?;
    if db.is_file() {
        let bak = db.with_file_name(format!("{}.bak", db.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        if !bak.exists() {
            fs::copy(db, &bak).map_err(|x| x.to_string())?;
        }
    }
    let now = chrono::Utc::now();
    use chrono::Datelike;
    let q_idx = now.year() * 4 + (now.month() as i32 - 1) / 3 - 1; // the previous quarter stays active (current + previous)
    let keep_from = format!("{}-Q{}", q_idx.div_euclid(4), q_idx.rem_euclid(4) + 1);
    let months: Vec<String> = {
        let mut st = con.prepare("SELECT DISTINCT substr(timestamp, 1, 7) FROM messages_fts WHERE timestamp IS NOT NULL").map_err(e)?;
        let rows = st.query_map([], |r| r.get::<_, Option<String>>(0)).map_err(e)?;
        rows.flatten().flatten().filter(|t| !t.is_empty()).collect()
    };
    let mut quarters: Vec<String> = months
        .iter()
        .filter(|t| t.len() >= 7 && t.is_char_boundary(7) && t[..4].chars().all(|c| c.is_ascii_digit()) && t[5..7].chars().all(|c| c.is_ascii_digit()))
        .map(|t| format!("{}-Q{}", t[..4].parse::<i32>().unwrap_or(0), (t[5..7].parse::<i32>().unwrap_or(1) - 1) / 3 + 1))
        .collect();
    quarters.sort();
    quarters.dedup();
    let mut archived = Vec::new();
    for q in quarters.into_iter().filter(|q| *q < keep_from) {
        let (year, qn) = (q[..4].parse::<i32>().unwrap_or(0), q[q.len() - 1..].parse::<i32>().unwrap_or(1));
        let (start, end) = quarter_bounds(year, qn);
        let shard = archives.join(format!("session-search-{q}.db"));
        ensure_schema(&Connection::open(&shard).map_err(e)?).map_err(e)?;
        con.execute("ATTACH DATABASE ?1 AS shard", [shard.to_string_lossy()]).map_err(e)?;
        let res = (|| -> Result<Option<i64>, String> {
            let before: i64 = con.query_row("SELECT count(*) FROM shard.messages_fts", [], |r| r.get(0)).map_err(e)?;
            let n: i64 = con.query_row("SELECT count(*) FROM messages_fts WHERE timestamp >= ?1 AND timestamp < ?2", params![start, end], |r| r.get(0)).map_err(e)?;
            if n == 0 {
                return Ok(None);
            }
            let tx = con.unchecked_transaction().map_err(e)?;
            tx.execute(
                "INSERT INTO shard.messages_fts (content, session_id, project, role, timestamp, cwd) \
                 SELECT content, session_id, project, role, timestamp, cwd FROM messages_fts WHERE timestamp >= ?1 AND timestamp < ?2",
                params![start, end],
            )
            .map_err(e)?;
            let after: i64 = tx.query_row("SELECT count(*) FROM shard.messages_fts", [], |r| r.get(0)).map_err(e)?;
            if after != before + n {
                return Err(format!("Mismatch copying {q}: expected {}, got {after}", before + n));
            }
            tx.execute("DELETE FROM messages_fts WHERE timestamp >= ?1 AND timestamp < ?2", params![start, end]).map_err(e)?;
            tx.commit().map_err(e)?;
            Ok(Some(n))
        })();
        con.execute("DETACH DATABASE shard", []).map_err(e)?;
        if let Some(n) = res? {
            archived.push((q, n));
        }
    }
    if !archived.is_empty() {
        con.execute("INSERT INTO messages_fts(messages_fts) VALUES('optimize')", []).map_err(e)?; // merge FTS segments, else VACUUM frees little
        con.execute_batch("VACUUM").map_err(e)?;
    }
    Ok(archived)
}

struct Opts {
    rebuild: bool,
    archive: bool,
    db: PathBuf,
    company: Company,
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let (mut rebuild, mut archive, mut db, mut roots, mut agents) = (false, false, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--rebuild" => rebuild = true,
            "--archive-quarterly" => archive = true,
            "--db" => db = Some(paths::expand_tilde(it.next().ok_or("--db needs a path")?)),
            "--company" => roots = Some(std::env::split_paths(it.next().ok_or("--company needs a path list")?).map(|p| paths::expand_tilde(&p.to_string_lossy())).collect()),
            "--company-agents" => agents = Some(split_list(it.next().ok_or("--company-agents needs a list")?)),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let db = db
        .or_else(|| std::env::var_os("AODD_SESSION_DB").filter(|v| !v.is_empty()).map(|v| paths::expand_tilde(&v.to_string_lossy())))
        .unwrap_or_else(|| paths::state().join("session-search.db"));
    let (env_roots, env_agents) = Company::from_env();
    Ok(Opts { rebuild, archive, db, company: Company::new(roots.unwrap_or(env_roots), agents.unwrap_or(env_agents)) })
}

pub fn run(args: &[String]) -> i32 {
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(m) => {
            eprintln!("{m}\nusage: aodd-hooks memory session-index [--rebuild | --archive-quarterly] [--db PATH] [--company DIRS] [--company-agents A,B]");
            return 2;
        }
    };
    match index(&o) {
        Ok(()) => 0,
        Err(m) => {
            eprintln!("session-index: {m}");
            1
        }
    }
}

fn index(o: &Opts) -> Result<(), String> {
    let e = |x: rusqlite::Error| x.to_string();
    let archives = o.db.parent().unwrap_or(Path::new(".")).join("archives");
    if let Some(d) = o.db.parent() {
        fs::create_dir_all(d).map_err(|x| x.to_string())?;
    }
    if o.rebuild && o.db.exists() {
        fs::remove_file(&o.db).map_err(|x| x.to_string())?;
    }
    let con = Connection::open(&o.db).map_err(e)?;
    con.busy_timeout(std::time::Duration::from_secs(30)).map_err(e)?; // the MCP search and the nightly run index concurrently
    ensure_schema(&con).map_err(e)?;

    if o.archive {
        let archived = archive_quarterly(&con, &o.db, &archives)?;
        let left: i64 = con.query_row("SELECT count(*) FROM messages_fts", [], |r| r.get(0)).map_err(e)?;
        for (q, n) in archived {
            println!("Archived {n} message(s) -> session-search-{q}.db");
        }
        println!("Active DB retained {left} message(s).");
        return Ok(());
    }

    let home = paths::user_home();
    let projects = home.join(".claude/projects");
    let codex = home.join(".codex/sessions");
    let agy_home = home.join(".gemini/antigravity-cli");
    let agy_files = sorted_glob(&agy_home.join("brain/*/.system_generated/logs/transcript.jsonl"));
    let vscode = sorted_glob(&home.join("Library/Application Support/Code*/User/workspaceStorage/*/chatSessions/*.json*"));
    let agy_cwd = if agy_files.is_empty() { HashMap::new() } else { agy_projects(&agy_home) };
    let mut files = sorted_glob(&projects.join("**/*.jsonl"));
    files.extend(sorted_glob(&codex.join("**/*.jsonl")));
    files.extend(agy_files);
    let n_vscode = vscode.len();
    files.extend(vscode);
    let vscode_from = files.len() - n_vscode;

    let mut purged = purge(&con, &o.company, "main").map_err(e)?;
    for shard in sorted_glob(&archives.join("session-search-*.db")) {
        con.execute("ATTACH DATABASE ?1 AS shard", [shard.to_string_lossy()]).map_err(e)?;
        let r = purge(&con, &o.company, "shard");
        con.execute("DETACH DATABASE shard", []).map_err(e)?;
        purged += r.map_err(e)?;
    }

    let (mut total, mut touched) = (0usize, 0usize);
    let tx = con.unchecked_transaction().map_err(e)?;
    for (i, path) in files.iter().enumerate() {
        let Ok(meta) = fs::metadata(path) else { continue };
        let (is_vscode, is_codex, is_agy) = (i >= vscode_from, path.starts_with(&codex), path.starts_with(&agy_home));
        let project = if is_codex || is_agy || is_vscode {
            String::new()
        } else {
            path.strip_prefix(&projects).ok().and_then(|r| r.components().next()).map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default()
        };
        if o.company.slug(&project) {
            continue;
        }
        let key = path.to_string_lossy().into_owned();
        let (mt, size) = (mtime(&meta), meta.len() as i64);
        let prev: Option<(f64, i64, i64)> = tx
            .query_row("SELECT mtime, size, bytes_indexed FROM indexed_files WHERE path = ?1", [&key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(e)?;
        let mut resume = 0usize;
        if let Some((old_mt, old_size, done)) = prev {
            if mt == old_mt && size == old_size {
                continue; // unchanged
            }
            if size >= old_size {
                resume = usize::try_from(done).unwrap_or(0); // grew: resume at the last offset; shrank: re-read it all
            }
        }
        let (added, new_offset) = if is_vscode {
            let rows = vscode_rows(path); // the patch log can rewrite earlier requests, so replace the whole session
            if let Some((_, _, sid, _, _)) = rows.first() {
                tx.execute("DELETE FROM messages_fts WHERE session_id = ?1", [sql_value(sid)]).map_err(e)?;
            }
            insert_rows(&tx, &o.company, &rows, "vscode").map_err(e)?;
            (rows.len(), size)
        } else {
            let Ok(data) = fs::read(path) else { continue };
            let added = if is_codex || is_agy {
                let rows = if is_codex {
                    codex_rows(path, &data, resume)
                } else {
                    let sid = path.ancestors().nth(3).and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let cwd = agy_cwd.get(&sid).cloned().unwrap_or_default();
                    agy_rows(&data, &sid, &cwd, resume)
                };
                insert_rows(&tx, &o.company, &rows, if is_codex { "codex" } else { "agy" }).map_err(e)?;
                rows.len()
            } else {
                index_claude(&tx, &o.company, &data, &project, resume).map_err(e)?
            };
            (added, data.len() as i64)
        };
        tx.execute(
            "INSERT INTO indexed_files (path, mtime, size, bytes_indexed) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(path) DO UPDATE SET mtime=excluded.mtime, size=excluded.size, bytes_indexed=excluded.bytes_indexed",
            params![key, mt, size, new_offset],
        )
        .map_err(e)?;
        total += added;
        touched += usize::from(added > 0);
    }
    tx.commit().map_err(e)?;
    let rows: i64 = con.query_row("SELECT count(*) FROM messages_fts", [], |r| r.get(0)).map_err(e)?;
    if purged > 0 {
        println!("Purged {purged} company message(s)");
    }
    println!("Indexed {total} new message(s) across {touched} file(s) ({} total transcripts scanned). {rows} messages in index.", files.len());
    Ok(())
}
