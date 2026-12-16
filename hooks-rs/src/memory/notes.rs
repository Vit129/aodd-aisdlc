//! Shared project notes: context / read / write / list / find / neighbors over `<vault>/memory-vault/<project>/`.
//! Port of a vault's `project_memory.py` + `vault_graph.py`; the same notes for every agent.
//!
//!   aodd-hooks memory notes <op> [--vault DIR] [--personal DIR] [--company DIRS] [JSON args]
//!
//! `op` is context|read|write|list|find|neighbors; JSON args are the MCP tool arguments (an object). Prints the
//! tool text; exit 0 on success, 2 on a refused request (message on stdout, prefixed `error: `), 1 on bad usage.
//! The vault comes from `--vault` or `AODD_VAULT_REPO`. Writes rebuild INDEX.md (`memory index`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::{clen, clip, py_str, read_lossy, resolve, vault, write_scan};
use crate::paths;

pub const KINDS: [&str; 6] = ["decision", "fact", "issue", "fix", "todo", "question"];
pub const STATUSES: [&str; 4] = ["verified", "historical", "unresolved", "superseded"];
const MAX_TEXT: usize = 1200;
const MAX_EVIDENCE: usize = 300;
const MAX_READ: usize = 20000;
const MAX_CONTEXT: usize = 6000;
const ENTRY_HEADING: &str = "## Entries";
const SKIP_DIRS: [&str; 3] = [".git", ".state", "__pycache__"];
const READONLY_PROJECTS: [&str; 1] = ["projects"];

pub const TOOL_HINT: &str = "Shared project memory (same notes for every agent; MCP server `memory`): the whole vault is \
readable and writable like a notes app: memory_list browses it, memory_find (scope='all' for every project) / memory_read \
look things up, memory_write(cwd, topic, kind, text, source_ai, status, evidence) to record a distilled decision, fact, issue, \
fix or open item. Never store chat text or prompts.";

static TOPIC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,63}$").unwrap());
pub(super) static SOURCE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9.-]{1,31}$").unwrap());
static PROJECT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").unwrap());
pub(super) static RAW_CHAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(^|\n)\s*(user|assistant|human|system|ai)\s*:|"role"\s*:|<\|im_(start|end)\|>|"type"\s*:\s*"(user|assistant|tool_use|tool_result)""#,
    )
    .unwrap()
});
static ENTRY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- \*\*\w+\*\* \((\w+)\) .*? — source: [^;]*?(?:; evidence: (.*))? <!-- pm:").unwrap());

pub type R<T> = Result<T, String>;

fn arg_str<'a>(a: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn vault_repo() -> R<PathBuf> {
    vault::repo().filter(|r| r.is_dir()).ok_or_else(|| format!("central memory repo is not cloned: {}", vault::clone_hint()))
}

pub(super) fn central() -> R<PathBuf> {
    Ok(vault_repo()?.join("memory-vault"))
}

fn state_dir() -> PathBuf {
    let d = paths::state().join("project-memory");
    let _ = fs::create_dir_all(&d);
    d
}

/// (name, dir) of a vault folder (`project`) or of the project at `cwd`.
pub fn target(a: &Map<String, Value>, readonly: bool) -> R<(String, PathBuf)> {
    if let Some(project) = a.get("project").filter(|v| !v.is_null() && v.as_str() != Some("")) {
        let p = project.as_str().unwrap_or("");
        if !PROJECT_RE.is_match(p).unwrap_or(false) || p.starts_with('.') || SKIP_DIRS.contains(&p) {
            return Err("project must be a vault folder name such as 'Tax-Planner' or 'general' (no '/', '..')".into());
        }
        let repo = vault_repo()?;
        if READONLY_PROJECTS.contains(&p) {
            if !readonly {
                return Err(format!("project '{p}' is read-only (auto-memory mirror); use memory_read only"));
            }
            let d = repo.join("projects");
            if resolve(&d).parent() != Some(resolve(&repo).as_path()) {
                return Err("projects memory dir resolves outside the central repo".into());
            }
            return Ok((p.into(), d));
        }
        let c = repo.join("memory-vault");
        let d = c.join(p);
        if resolve(&d).parent() != Some(resolve(&c).as_path()) {
            return Err("project memory dir resolves outside the central repo".into());
        }
        return Ok((p.into(), d));
    }
    let cwd = arg_str(a, "cwd").unwrap_or("");
    let (name, d) = vault::target(cwd)?;
    if READONLY_PROJECTS.contains(&name.as_str()) && !readonly {
        return Err(format!("project '{name}' is read-only (reserved for auto-memory mirror)"));
    }
    Ok((name, d))
}

/// base/rel, refusing absolute paths, '..' parts and symlinks that escape base.
fn inside(base: &Path, rel: Option<&Value>) -> R<PathBuf> {
    let rel = rel.and_then(Value::as_str).filter(|s| !s.is_empty() && !s.contains('\0'));
    let Some(rel) = rel else { return Err("path must be a non-empty relative path".into()) };
    let pr = Path::new(rel);
    if pr.is_absolute() || rel.starts_with('~') || pr.components().any(|c| c == Component::ParentDir) {
        return Err("path must be relative to the project memory dir, without '..'".into());
    }
    let p = base.join(pr);
    let (b, r) = (resolve(base), resolve(&p));
    if r != b && !r.starts_with(&b) {
        return Err("path resolves outside the project memory dir".into());
    }
    Ok(p)
}

/// Python `" ".join(s.split())` with the length check of `_one_line`.
pub(super) fn one_line(v: Option<&Value>, field: &str, limit: usize, required: bool) -> R<String> {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(_) => return Err(format!("{field} must be a string")),
    };
    if s.is_empty() {
        return if required { Err(format!("{field} is required")) } else { Ok(s) };
    }
    if clen(&s) > limit {
        return Err(format!("{field} is longer than {limit} characters: distil it to the decision/fact itself"));
    }
    Ok(s)
}

pub(super) fn scan(text: &str) -> Option<String> {
    if let Some(r) = write_scan::secret(text) {
        return Some(write_scan::deny_text("note.md", &r));
    }
    write_scan::advice(text).map(|n| write_scan::advice_text("note.md", &n))
}

/// Python `repr()` of a str: single quotes unless the text holds a single quote and no double quote.
pub fn py_repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

pub(super) fn casefold(s: &str) -> String {
    s.to_lowercase()
}

pub(super) struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: flock on an owned, open descriptor.
        unsafe { libc_flock(&self.0, 8) };
    }
}

#[cfg(unix)]
unsafe fn libc_flock(f: &File, op: i32) {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }
    unsafe { flock(f.as_raw_fd(), op) };
}

pub(super) fn lock(name: &str) -> R<Lock> {
    let f = OpenOptions::new().create(true).write(true).truncate(true).open(state_dir().join(format!("{name}.lock")))
        .map_err(|e| format!("cannot open lock: {e}"))?;
    // SAFETY: LOCK_EX on an owned descriptor; released in Drop.
    unsafe { libc_flock(&f, 2) };
    Ok(Lock(f))
}

pub(super) fn atomic_write(path: &Path, text: &str) -> R<()> {
    let dir = path.parent().ok_or("no parent dir")?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write failed: {e}"));
    }
    Ok(())
}

fn rel_of(base: &Path, p: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().into_owned()
}

pub fn write(a: &Map<String, Value>) -> R<String> {
    let (name, d) = target(a, false)?;
    let topic = arg_str(a, "topic").filter(|t| TOPIC_RE.is_match(t).unwrap_or(false));
    let Some(topic) = topic else { return Err("topic must be a slug like 'auth-flow' (a-z, 0-9, '-', max 64)".into()) };
    let kind = a.get("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k));
    let Some(kind) = kind else { return Err(format!("kind must be one of {}", KINDS.join(", "))) };
    let status = match a.get("status") {
        None => "verified",
        Some(v) => v.as_str().filter(|s| STATUSES.contains(s)).ok_or_else(|| format!("status must be one of {}", STATUSES.join(", ")))?,
    };
    let source = a.get("source_ai").and_then(Value::as_str).filter(|s| SOURCE_RE.is_match(s).unwrap_or(false));
    let Some(source) = source else { return Err("source_ai must name the AI that wrote this, e.g. claude, codex, agy".into()) };
    if let Some(t) = a.get("text").and_then(Value::as_str) {
        if RAW_CHAT.is_match(t).unwrap_or(false) {
            return Err("looks like a raw chat/prompt transcript; store the distilled decision or fact instead".into());
        }
    }
    let text = one_line(a.get("text"), "text", MAX_TEXT, true)?;
    let evidence = one_line(a.get("evidence"), "evidence", MAX_EVIDENCE, false)?;
    let title = one_line(a.get("title"), "title", 80, false)?;
    for (field, v) in [("text", &text), ("evidence", &evidence), ("title", &title)] {
        if v.is_empty() {
            continue;
        }
        if let Some(why) = scan(v) {
            return Err(format!("{field} refused: {why}"));
        }
        if v.contains("<!--") || v.contains("-->") {
            return Err(format!("{field} must not contain HTML comments"));
        }
    }
    let eid: String = hex(&Sha256::digest(format!("{kind}\n{}", casefold(&text)).as_bytes()))[..12].to_string();
    let date = chrono::Utc::now().format("%Y-%m-%d");
    let prov = if evidence.is_empty() { format!("source: {source}, {date}") } else { format!("source: {source}, {date}; evidence: {evidence}") };
    let line = format!("- **{kind}** ({status}) {text} — {prov} <!-- pm:{eid} -->");

    let _guard = lock(&name)?;
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let kd = d.join("knowledge");
    fs::create_dir_all(&kd).map_err(|e| e.to_string())?;
    if resolve(&kd).parent() != Some(resolve(&d).as_path()) {
        return Err("knowledge/ resolves outside the project memory dir".into());
    }
    let f = inside(&d, Some(&Value::String(format!("knowledge/{topic}.md"))))?;
    if f.is_symlink() {
        return Err("refusing to write through a symlinked note".into());
    }
    let central = d.parent().map(Path::to_path_buf).unwrap_or_default();
    let shown = rel_of(&central, &f);
    let old = if f.is_file() { fs::read_to_string(&f).map_err(|e| e.to_string())? } else { String::new() };
    let mut lines: Vec<String> = old.lines().map(str::to_string).collect();
    let marker = format!("<!-- pm:{eid} -->");
    let result;
    if let Some(i) = lines.iter().position(|l| l.contains(&marker)) {
        if let Ok(Some(m)) = ENTRY_RE.captures(&lines[i]) {
            let same_status = m.get(1).map(|x| x.as_str()) == Some(status);
            let same_ev = m.get(2).map_or("", |x| x.as_str()) == evidence;
            if same_status && same_ev {
                return Ok(format!("unchanged {shown} (entry {eid} already recorded)"));
            }
        }
        lines[i] = line;
        result = "updated";
    } else {
        if lines.is_empty() {
            let t = if title.is_empty() { capitalize(&topic.replace('-', " ")) } else { title.clone() };
            lines = vec![
                format!("# {t}"),
                String::new(),
                "Distilled project knowledge shared by Claude, Codex and agy. One line per item, with source AI, date, evidence and status.".into(),
                String::new(),
            ];
        }
        if !lines.iter().any(|l| l == ENTRY_HEADING) {
            if lines.last().map(String::as_str) != Some("") {
                lines.push(String::new());
            }
            lines.push(ENTRY_HEADING.into());
        }
        lines.push(line);
        result = "added";
    }
    let body = format!("{}\n", lines.join("\n").trim_end_matches('\n'));
    atomic_write(&f, &body)?;
    super::index::rebuild(&d).map_err(|e| format!("cannot rebuild INDEX.md: {e}"))?;
    Ok(format!("{result} {shown} (entry {eid}); INDEX.md rebuilt"))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn read(a: &Map<String, Value>) -> R<String> {
    let (_, d) = target(a, true)?;
    let f = inside(&d, a.get("path"))?;
    if f.extension().and_then(|e| e.to_str()) != Some("md") || !f.is_file() {
        return Err(format!("no such note: {}", a.get("path").and_then(Value::as_str).unwrap_or("None")));
    }
    let text = read_lossy(&f).unwrap_or_default();
    Ok(if clen(&text) <= MAX_READ { text } else { format!("{}\n… (truncated at {MAX_READ} chars)", clip(&text, MAX_READ)) })
}

/// Every .md under base (os.walk order: a folder's files sorted, then its sub-folders sorted), skipping
/// machine dirs, dot dirs and anything that resolves outside base.
fn vault_files(base: &Path) -> Vec<PathBuf> {
    let real = resolve(base);
    let mut out = Vec::new();
    walk(base, &real, &mut out);
    out
}

fn walk(dir: &Path, real: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&n.as_str()) && !n.starts_with('.') {
                dirs.push(n);
            }
        } else {
            files.push(n);
        }
    }
    files.sort();
    dirs.sort();
    for n in files {
        let f = dir.join(&n);
        if n.ends_with(".md") && resolve(&f).starts_with(real) && resolve(&f) != real {
            out.push(f);
        }
    }
    for n in dirs {
        walk(&dir.join(n), real, out);
    }
}

fn project_memory_files(repo: &Path) -> Vec<(String, PathBuf)> {
    let projects = repo.join("projects");
    let mut out = Vec::new();
    if !projects.is_dir() || resolve(&projects).parent() != Some(resolve(repo).as_path()) {
        return out;
    }
    let pr = resolve(&projects);
    let mut slugs: Vec<PathBuf> = fs::read_dir(&projects).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    slugs.sort();
    for slug in slugs {
        let n = slug.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if SKIP_DIRS.contains(&n.as_str()) || n.starts_with('.') || !slug.is_dir() {
            continue;
        }
        let mem = slug.join("memory");
        if !mem.is_dir() || !resolve(&mem).starts_with(&pr) || resolve(&mem) == pr {
            continue;
        }
        for f in vault_files(&mem) {
            out.push((format!("projects/{}", rel_of(&projects, &f)), f));
        }
    }
    out
}

fn all_vault_files() -> R<Vec<(String, PathBuf)>> {
    let repo = vault_repo()?;
    let c = repo.join("memory-vault");
    let mut out: Vec<(String, PathBuf)> = vault_files(&c).into_iter().map(|f| (rel_of(&c, &f), f)).collect();
    out.extend(project_memory_files(&repo));
    Ok(out)
}

/// Append accessed vault-relative paths to vault-access.jsonl (fail-open).
pub fn log_access(paths: &[String], tool: &str) {
    let clean: Vec<&String> = paths.iter().filter(|p| !p.trim().is_empty()).take(20).collect();
    if clean.is_empty() {
        return;
    }
    let file = paths::state().join("vault-access.jsonl");
    let t = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let list: Vec<String> = clean.iter().map(|p| py_str(p, false)).collect();
    let rec = format!("{{\"t\": \"{t}\", \"tool\": {}, \"paths\": [{}]}}\n", py_str(tool, false), list.join(", "));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(rec.as_bytes());
    }
}

// ---- hybrid fusion (FTS/keyword + optional vector hits), port of memory_hybrid ----

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: String,
    pub line: i64,
    pub heading: String,
    pub snippet: String,
    pub sources: Vec<&'static str>,
    pub score: f64,
}

static FTS_LINE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?):(\d+):\s*(.*)$").unwrap());
static HEADING_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[([^\]]+)\]\s*(.*)$").unwrap());
static SUPERSEDED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\((superseded|historical)\)|status:\s*(superseded|historical)\b").unwrap());

pub(super) fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace())
}

pub fn parse_fts_hit(line: &str) -> Hit {
    let l = py_strip(line);
    let mk = |path: &str, n: i64, heading: &str, snippet: &str| Hit {
        path: path.into(),
        line: n,
        heading: heading.into(),
        snippet: snippet.into(),
        sources: vec![],
        score: 0.0,
    };
    let Ok(Some(m)) = FTS_LINE_RE.captures(l) else { return mk("", 1, "", l) };
    let rest = m.get(3).map_or("", |x| x.as_str());
    let n = m.get(2).and_then(|x| x.as_str().parse().ok()).unwrap_or(1);
    let path = m.get(1).map_or("", |x| x.as_str());
    match HEADING_PREFIX_RE.captures(rest) {
        Ok(Some(h)) => mk(path, n, py_strip(h.get(1).map_or("", |x| x.as_str())), py_strip(h.get(2).map_or("", |x| x.as_str()))),
        _ => mk(path, n, "", py_strip(rest)),
    }
}

pub fn temporal_weight(path: &str, snippet: &str) -> f64 {
    if SUPERSEDED_RE.is_match(snippet).unwrap_or(false) {
        return 0.7;
    }
    let p = path.replace('\\', "/");
    if p.starts_with("archive/") || p.starts_with("_archive/") || p.contains("/archive/") || p.contains("/_archive/") {
        return 0.85;
    }
    if p.starts_with("wiki/pages/") {
        return 1.15;
    }
    if p.contains("/knowledge/") || p.starts_with("knowledge/") {
        return 1.05;
    }
    if p.contains("/plans/") || p.starts_with("plans/") {
        return 0.90;
    }
    1.0
}

/// Python `round(x, 6)` (round half to even on the decimal value is close enough at 1e-6 for ranking).
fn round6(x: f64) -> f64 {
    (x * 1e6).round_ties_even() / 1e6
}

pub fn rrf_fuse(fts: &[Hit], vec: &[Hit], limit: usize) -> Vec<Hit> {
    let k = 60.0;
    let mut order: Vec<(String, String)> = Vec::new();
    let mut merged: HashMap<(String, String), Hit> = HashMap::new();
    let key = |h: &Hit| {
        let hd = casefold(py_strip(&h.heading));
        (h.path.clone(), if hd.is_empty() { format!("L{}", h.line) } else { hd })
    };
    for (src, hits) in [("fts", fts), ("vec", vec)] {
        for (rank, h) in hits.iter().enumerate() {
            let kk = key(h);
            let e = merged.entry(kk.clone()).or_insert_with(|| {
                order.push(kk.clone());
                Hit { sources: vec![], score: 0.0, ..h.clone() }
            });
            e.score += 1.0 / (k + rank as f64 + 1.0);
            if !e.sources.contains(&src) {
                e.sources.push(src);
            }
        }
    }
    let mut out: Vec<Hit> = order
        .into_iter()
        .filter_map(|kk| merged.remove(&kk))
        .map(|mut e| {
            e.score = round6(e.score * temporal_weight(&e.path, &e.snippet));
            e
        })
        .collect();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then_with(|| a.path.cmp(&b.path)).then(a.line.cmp(&b.line)));
    out.truncate(limit);
    out
}

pub fn format_hit(h: &Hit) -> String {
    let head = if h.heading.is_empty() { String::new() } else { format!("[{}] ", h.heading) };
    let suffix = if h.sources == ["vec"] { " (semantic)" } else { "" };
    format!("{}:{}: {head}{}{suffix}", h.path, h.line, h.snippet)
}

fn scan_lines(files: &[(String, PathBuf)], q: &str, cap: usize) -> Vec<String> {
    let mut hits = Vec::new();
    for (rel, f) in files {
        let text = read_lossy(f).unwrap_or_default();
        for (n, l) in text.lines().enumerate() {
            if casefold(l).contains(q) {
                hits.push(format!("{rel}:{}: {}", n + 1, clip(py_strip(l), 300)));
                if hits.len() >= cap {
                    return hits;
                }
            }
        }
    }
    hits
}

// ---- ranked full-text index, port of vault_index: SQLite FTS5 (trigram) in the state dir, rebuildable ----

static HEADING_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{1,6}\s+(.+?)\s*#*\s*$").unwrap());
const FTS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY, mtime_ns INTEGER, size INTEGER);
CREATE VIRTUAL TABLE IF NOT EXISTS chunks USING fts5(path UNINDEXED, heading UNINDEXED, line UNINDEXED, body, tokenize='trigram');";

/// Markdown -> [(heading, 1-based start line, body incl. heading line)].
pub fn split_sections(text: &str) -> Vec<(String, i64, String)> {
    let mut out = Vec::new();
    let (mut heading, mut start, mut buf): (String, i64, Vec<&str>) = (String::new(), 1, Vec::new());
    for (i, line) in text.lines().enumerate() {
        if let Ok(Some(m)) = HEADING_RE.captures(line) {
            let joined = buf.join("\n");
            if !joined.trim().is_empty() {
                out.push((heading.clone(), start, joined.trim_end().to_string()));
            }
            heading = m.get(1).map_or("", |x| x.as_str()).to_string();
            start = i as i64 + 1;
            buf.clear();
        }
        buf.push(line);
    }
    let joined = buf.join("\n");
    if !joined.trim().is_empty() {
        out.push((heading, start, joined.trim_end().to_string()));
    }
    out
}

fn mtime_ns(m: &fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    m.mtime() * 1_000_000_000 + m.mtime_nsec()
}

fn hit_line(body: &str, start: i64, terms: &[String]) -> (i64, String) {
    let lines: Vec<&str> = body.lines().collect();
    for want_all in [true, false] {
        for (i, l) in lines.iter().enumerate() {
            let low = casefold(l);
            let ok = if want_all { terms.iter().all(|t| low.contains(t.as_str())) } else { terms.iter().any(|t| low.contains(t.as_str())) };
            if ok {
                return (start + i as i64, l.to_string());
            }
        }
    }
    (start, lines.first().map_or(String::new(), |l| l.to_string()))
}

/// Ranked (BM25) sections holding every query term. Ok(None) when a term is under 3 chars (caller scans).
fn fts_search(files: &[(String, PathBuf)], q: &str, limit: usize) -> rusqlite::Result<Option<Vec<String>>> {
    let terms: Vec<String> = q.split_whitespace().map(casefold).collect();
    if terms.is_empty() || terms.iter().any(|t| clen(t) < 3) {
        return Ok(None);
    }
    let matcher = terms.iter().map(|t| format!("\"{}\"", t.replace('"', "\"\""))).collect::<Vec<_>>().join(" AND ");
    let db = paths::state().join("vault-index.db");
    let _ = fs::create_dir_all(paths::state());
    let mut con = rusqlite::Connection::open(&db)?;
    con.busy_timeout(std::time::Duration::from_secs(10))?;
    con.pragma_update(None, "journal_mode", "WAL")?;
    con.execute_batch(FTS_SCHEMA)?;
    let tx = con.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut known: HashMap<String, (i64, i64)> = HashMap::new();
        let mut st = tx.prepare("SELECT path, mtime_ns, size FROM files")?;
        for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))? {
            let (p, v) = r?;
            known.insert(p, v);
        }
        drop(st);
        let mut seen = BTreeSet::new();
        for (rel, f) in files {
            seen.insert(rel.clone());
            let Ok(m) = fs::metadata(f) else { continue };
            let cur = (mtime_ns(&m), m.len() as i64);
            if known.get(rel) == Some(&cur) {
                continue;
            }
            tx.execute("DELETE FROM chunks WHERE path = ?", [rel])?;
            for (h, ln, b) in split_sections(&read_lossy(f).unwrap_or_default()) {
                tx.execute("INSERT INTO chunks(path, heading, line, body) VALUES (?, ?, ?, ?)", rusqlite::params![rel, h, ln, b])?;
            }
            tx.execute("INSERT OR REPLACE INTO files VALUES (?, ?, ?)", rusqlite::params![rel, cur.0, cur.1])?;
        }
        for rel in known.keys().filter(|k| !seen.contains(*k)) {
            tx.execute("DELETE FROM chunks WHERE path = ?", [rel])?;
            tx.execute("DELETE FROM files WHERE path = ?", [rel])?;
        }
    }
    tx.commit()?;
    let mut st = con.prepare("SELECT path, heading, line, body FROM chunks WHERE chunks MATCH ? ORDER BY bm25(chunks) LIMIT ?")?;
    let rows = st.query_map(rusqlite::params![matcher, limit as i64], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (path, heading, start, body) = r?;
        let (n, line) = hit_line(&body, start, &terms);
        let head = if heading.is_empty() { String::new() } else { format!("[{heading}] ") };
        out.push(format!("{path}:{n}: {head}{}", clip(py_strip(&line), 300)));
    }
    Ok(Some(out))
}

// ---- optional semantic hits: a JSON-lines worker named by AODD_VECTOR_CMD (protocol: {"ready":true} first, then
// one {"op":"search","query","limit","project"} -> {"hits":[{path,line,heading,snippet}]} per line) ----

struct Vector {
    child: std::process::Child,
    rx: std::sync::mpsc::Receiver<String>,
}

static VECTOR: std::sync::Mutex<Option<Option<Vector>>> = std::sync::Mutex::new(None);

fn start_vector() -> Option<Vector> {
    use std::io::BufRead;
    let cmd = std::env::var("AODD_VECTOR_CMD").ok().filter(|c| !c.trim().is_empty())?;
    if std::env::var("MEMORY_VECTOR_DISABLE").as_deref() == Ok("1") {
        return None;
    }
    let mut child = std::process::Command::new("sh")
        .args(["-c", &cmd])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let ready = rx.recv_timeout(std::time::Duration::from_secs(25)).ok()?;
    if serde_json::from_str::<Value>(&ready).ok()?.get("ready").and_then(Value::as_bool) != Some(true) {
        let _ = child.kill();
        return None;
    }
    Some(Vector { child, rx })
}

pub(super) fn vector_hits(query: &str, limit: usize, project: Option<&str>, mode: &str) -> Vec<Hit> {
    if mode != "semantic" && !paths::state().join("vault-vectors.db").is_file() {
        return Vec::new();
    }
    let mut guard = VECTOR.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(start_vector());
    }
    let Some(Some(v)) = guard.as_mut() else { return Vec::new() };
    let req = serde_json::json!({"op": "search", "query": query, "limit": limit, "project": project});
    let sent = v.child.stdin.as_mut().is_some_and(|w| writeln!(w, "{req}").and_then(|_| w.flush()).is_ok());
    let resp = if sent { v.rx.recv_timeout(std::time::Duration::from_secs(8)).ok() } else { None };
    let Some(resp) = resp else {
        let _ = v.child.kill();
        *guard = Some(None);
        return Vec::new();
    };
    let hits = serde_json::from_str::<Value>(&resp).ok().and_then(|r| r.get("hits").cloned());
    hits.and_then(|h| h.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|h| {
            let s = |k: &str| h.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            Hit { path: s("path"), line: h.get("line").and_then(Value::as_i64).unwrap_or(1), heading: s("heading"), snippet: s("snippet"), sources: vec![], score: 0.0 }
        })
        .collect()
}

const READ_FOOTER: &str = "(read one with memory_read project=<first path part>, path=<rest>)";

pub fn find(a: &Map<String, Value>) -> R<String> {
    let mode = a.get("mode").and_then(Value::as_str).unwrap_or("hybrid");
    if !["hybrid", "keyword", "semantic"].contains(&mode) {
        return Err("mode must be 'hybrid', 'keyword', or 'semantic'".into());
    }
    let raw_q = one_line(a.get("query"), "query", 200, true)?;
    let q = casefold(&raw_q);
    let limit = match a.get("limit") {
        None | Some(Value::Null) => 20,
        Some(v) => v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or("limit must be an integer")?,
    }
    .clamp(1, 100) as usize;
    let cap = if mode == "hybrid" { limit * 2 } else { limit };
    let scope = a.get("scope").and_then(Value::as_str).unwrap_or("project");
    if scope == "all" {
        let c = central()?;
        if !c.is_dir() {
            return Err(format!("central memory repo is not cloned: {}", vault::clone_hint()));
        }
        let mut plain = false;
        let ranked = if mode == "semantic" {
            Vec::new()
        } else {
            let files = all_vault_files()?;
            match fts_search(&files, &q, cap) {
                Ok(Some(r)) => r,
                Ok(None) => {
                    plain = true;
                    scan_lines(&files, &q, cap)
                }
                Err(e) => {
                    eprintln!("memory_find: vault index unavailable ({e}); scanning instead");
                    plain = true;
                    scan_lines(&files, &q, cap)
                }
            }
        };
        let footer = if plain { READ_FOOTER.to_string() } else { format!("(ranked sections; {}", &READ_FOOTER[1..]) };
        if mode == "keyword" {
            return Ok(if ranked.is_empty() {
                format!("no match for {} in the vault", py_repr(&raw_q))
            } else {
                format!("{}\n{footer}", ranked.iter().take(limit).cloned().collect::<Vec<_>>().join("\n"))
            });
        }
        let fts: Vec<Hit> = ranked.iter().map(|l| parse_fts_hit(l)).collect();
        let vec = vector_hits(&raw_q, limit * 2, None, mode);
        let fused = rrf_fuse(&fts, &vec, limit);
        if fused.is_empty() {
            return Ok(format!("no match for {} in the vault", py_repr(&raw_q)));
        }
        let footer = if plain && vec.is_empty() { READ_FOOTER.to_string() } else { format!("(ranked sections; {}", &READ_FOOTER[1..]) };
        return Ok(format!("{}\n{footer}", fused.iter().map(format_hit).collect::<Vec<_>>().join("\n")));
    }
    if scope != "project" {
        return Err("scope must be 'project' or 'all'".into());
    }
    let (name, d) = target(a, false)?;
    if !d.is_dir() {
        return Ok("(no notes for this project yet)".into());
    }
    let mut kw = Vec::new();
    if mode != "semantic" {
        let base = resolve(&d);
        let mut files = vec![d.join("INDEX.md")];
        for sub in ["knowledge", "plans"] {
            let mut v: Vec<PathBuf> = super::files_under(&d.join(sub)).into_iter().filter(|p| super::is_md(&p.to_string_lossy())).collect();
            v.sort();
            files.extend(v);
        }
        let files: Vec<(String, PathBuf)> = files
            .into_iter()
            .filter(|f| f.is_file() && resolve(f).starts_with(&base) && resolve(f) != base)
            .map(|f| (rel_of(&d, &f), f))
            .collect();
        kw = scan_lines(&files, &q, cap);
        if mode == "keyword" {
            return Ok(if kw.is_empty() {
                format!("no match for {}", py_repr(&raw_q))
            } else {
                kw.into_iter().take(limit).collect::<Vec<_>>().join("\n")
            });
        }
    }
    let fts: Vec<Hit> = kw.iter().map(|l| parse_fts_hit(l)).collect();
    let prefix = format!("{name}/");
    let vec: Vec<Hit> = vector_hits(&raw_q, limit * 2, Some(&name), mode)
        .into_iter()
        .filter_map(|mut h| {
            h.path = h.path.strip_prefix(&prefix)?.to_string();
            Some(h)
        })
        .collect();
    let fused = rrf_fuse(&fts, &vec, limit);
    if fused.is_empty() {
        return Ok(format!("no match for {}", py_repr(&raw_q)));
    }
    Ok(fused.iter().map(format_hit).collect::<Vec<_>>().join("\n"))
}

pub fn list(a: &Map<String, Value>) -> R<String> {
    let has = |k| arg_str(a, k).is_some();
    if !has("project") && !has("cwd") {
        let c = central()?;
        if !c.is_dir() {
            return Err(format!("central memory repo is not cloned: {}", vault::clone_hint()));
        }
        let mut dirs: Vec<PathBuf> = fs::read_dir(&c).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        dirs.sort();
        let rows: Vec<String> = dirs
            .iter()
            .filter(|x| {
                let n = x.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                x.is_dir() && !SKIP_DIRS.contains(&n.as_str()) && !n.starts_with('.')
            })
            .map(|x| format!("- {} ({} notes)", x.file_name().unwrap().to_string_lossy(), vault_files(x).len()))
            .collect();
        return Ok(format!("Vault folders (use project=<name>):\n{}", rows.join("\n")));
    }
    let (name, d) = target(a, false)?;
    if !d.is_dir() {
        return Ok(format!("(no notes in {name} yet)"));
    }
    let out: Vec<String> = vault_files(&d)
        .iter()
        .map(|f| {
            let text = read_lossy(f).unwrap_or_default();
            let first = text.lines().find(|l| l.starts_with('#')).unwrap_or("");
            format!("- {}  {}", rel_of(&d, f), clip(first.trim_start_matches(['#', ' ']), 80))
        })
        .collect();
    Ok(format!("{name}:\n{}", if out.is_empty() { "(empty)".into() } else { out.join("\n") }))
}

pub fn context(a: &Map<String, Value>) -> R<String> {
    let (name, d) = target(a, false)?;
    let head = format!("# Project memory: {name}\nDir: {}\n{TOOL_HINT}\n", d.display());
    let idx = d.join("INDEX.md");
    if !idx.is_file() {
        return Ok(format!("{head}\n(no notes yet for this project)"));
    }
    let body = read_lossy(&idx).unwrap_or_default();
    let body = if clen(&body) > MAX_CONTEXT {
        format!("{}\n… (INDEX truncated; use memory_read with path INDEX.md)", clip(&body, MAX_CONTEXT))
    } else {
        body
    };
    Ok(format!("{head}\n{body}"))
}

// ---- link graph, port of vault_graph ----

static WIKI_LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]|#]+)(?:[#|][^\]]*)?\]\]").unwrap());
static MD_LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?<!!)\[[^\]\n]*\]\(([^)\s]+)").unwrap());
static CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?ms)^(`{3,}|~{3,}).*?^\1|`[^`\n]*`").unwrap());
static BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\n*<!-- auto:backlinks -->.*?<!-- /auto:backlinks -->\n*").unwrap());
static SCHEME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[a-zA-Z][a-zA-Z0-9+.-]*:|/)").unwrap());

pub(super) struct Node {
    pub(super) title: String,
    pub(super) updated: String,
}

pub(super) struct Graph {
    pub(super) nodes: BTreeMap<String, Node>,
    /// node paths in scan order (Python dict insertion order: sorted by path parts)
    pub(super) order: Vec<String>,
    pub(super) outgoing: HashMap<String, Vec<String>>,
    pub(super) incoming: HashMap<String, Vec<String>>,
}

fn meta_str(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "True".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) if n.as_f64() == Some(0.0) => String::new(),
        other => other.to_string(),
    }
}

pub(super) fn split_frontmatter(text: &str) -> (HashMap<String, String>, String) {
    let mut meta = HashMap::new();
    if !(text.starts_with("---\n") && text[4..].contains("\n---\n")) {
        return (meta, text.to_string());
    }
    let (head, body) = text[4..].split_once("\n---\n").unwrap();
    for line in head.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let val = py_strip(v);
        let parsed = match serde_json::from_str::<Value>(val) {
            Ok(j) => meta_str(&j),
            Err(_) => val.trim_matches(['"', '\'']).to_string(),
        };
        meta.insert(py_strip(k).to_string(), parsed);
    }
    (meta, body.to_string())
}

/// Which notes are graph nodes. `Full`: wiki pages, knowledge and plans, skipping `_archive` and `archive`.
/// `Knowledge`: wiki pages and knowledge only, skipping `_archive` (the backlinks scope).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scope {
    Full,
    Knowledge,
}

fn node_files(v: &Path, scope: Scope) -> Vec<PathBuf> {
    if !v.is_dir() {
        return vec![];
    }
    let real = resolve(v);
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(v.join("wiki/pages")) {
        files.extend(rd.flatten().map(|e| e.path()).filter(|p| super::is_md(&p.to_string_lossy())));
    }
    let mut projs: Vec<PathBuf> = fs::read_dir(v).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    projs.sort();
    for p in projs {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !p.is_dir() || n.starts_with('_') || n.starts_with('.') || n == "wiki" {
            continue;
        }
        let subs: &[&str] = if scope == Scope::Full { &["knowledge", "plans"] } else { &["knowledge"] };
        for sub in subs {
            files.extend(super::files_under(&p.join(sub)).into_iter().filter(|f| super::is_md(&f.to_string_lossy())));
        }
    }
    files.sort();
    files
        .into_iter()
        .filter(|f| {
            f.is_file()
                && !f.is_symlink()
                && !f.components().any(|c| match c.as_os_str().to_str() {
                    Some("_archive") => true,
                    Some("archive") => scope == Scope::Full,
                    _ => false,
                })
                && resolve(f).starts_with(&real)
                && resolve(f) != real
        })
        .collect()
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn link_targets(body: &str) -> (Vec<String>, Vec<String>) {
    let clean = BLOCK_RE.replace_all(body, "\n");
    let clean = CODE_RE.replace_all(&clean, "");
    let wiki: BTreeSet<String> = WIKI_LINK_RE
        .captures_iter(&clean)
        .flatten()
        .filter_map(|c| c.get(1).map(|m| py_strip(m.as_str()).to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    let mut md = BTreeSet::new();
    for c in MD_LINK_RE.captures_iter(&clean).flatten() {
        let t = c.get(1).map_or("", |m| m.as_str());
        let t = unquote(t.split('#').next().unwrap_or(""));
        if t.ends_with(".md") && !SCHEME_RE.is_match(&t).unwrap_or(false) {
            md.insert(t);
        }
    }
    (wiki.into_iter().collect(), md.into_iter().collect())
}

/// posixpath.normpath for relative paths.
pub fn normpath(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|l| *l != "..") {
                    parts.pop();
                } else {
                    parts.push("..");
                }
            }
            x => parts.push(x),
        }
    }
    if parts.is_empty() { ".".into() } else { parts.join("/") }
}

fn stem(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

fn scan_graph(v: &Path) -> Graph {
    scan_graph_in(v, Scope::Full)
}

pub(super) fn scan_graph_in(v: &Path, scope: Scope) -> Graph {
    let mut nodes = BTreeMap::new();
    let mut order = Vec::new();
    let mut by_stem: HashMap<String, Vec<String>> = HashMap::new();
    let mut raw: Vec<(String, (Vec<String>, Vec<String>))> = Vec::new();
    for f in node_files(v, scope) {
        let rel = rel_of(v, &f);
        let text = read_lossy(&f).unwrap_or_default();
        let (meta, body) = split_frontmatter(&text);
        let title = meta.get("title").map(|t| py_strip(t).to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| {
            body.lines().find(|l| l.starts_with("# ")).map(|l| py_strip(&l[2..]).to_string()).unwrap_or_else(|| stem(&rel).to_string())
        });
        nodes.insert(rel.clone(), Node { title, updated: meta.get("updated").cloned().unwrap_or_default() });
        order.push(rel.clone());
        by_stem.entry(stem(&rel).to_string()).or_default().push(rel.clone());
        raw.push((rel, link_targets(&body)));
    }
    let resolve_link = |src: &str, kind: &str, t: &str| -> Option<String> {
        let sp = src.split('/').next().unwrap_or("");
        if kind == "md" {
            let dir = src.rsplit_once('/').map_or("", |x| x.0);
            let cand = normpath(&format!("{dir}/{t}"));
            return nodes.contains_key(&cand).then_some(cand);
        }
        let tt = if t.ends_with(".md") { t.to_string() } else { format!("{t}.md") };
        for cand in [format!("wiki/pages/{tt}"), tt.clone(), format!("{sp}/{tt}")] {
            let n = normpath(&cand);
            if nodes.contains_key(&n) {
                return Some(n);
            }
        }
        if !t.contains('/') {
            let cands = by_stem.get(stem(t)).cloned().unwrap_or_default();
            let same: Vec<String> = cands.iter().filter(|c| c.split('/').next() == Some(sp)).cloned().collect();
            let pool = if same.is_empty() { cands } else { same };
            if pool.len() == 1 {
                return Some(pool[0].clone());
            }
        }
        None
    };
    let mut outgoing: HashMap<String, Vec<String>> = nodes.keys().map(|k| (k.clone(), vec![])).collect();
    let mut incoming: HashMap<String, BTreeSet<String>> = nodes.keys().map(|k| (k.clone(), BTreeSet::new())).collect();
    for (src, (wiki, md)) in &raw {
        let mut ts = BTreeSet::new();
        for t in wiki {
            if let Some(r) = resolve_link(src, "wiki", t).filter(|r| r != src) {
                ts.insert(r);
            }
        }
        for t in md {
            if let Some(r) = resolve_link(src, "md", t).filter(|r| r != src) {
                ts.insert(r);
            }
        }
        for d in &ts {
            incoming.get_mut(d).unwrap().insert(src.clone());
        }
        outgoing.insert(src.clone(), ts.into_iter().collect());
    }
    let incoming = incoming.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect();
    Graph { nodes, order, outgoing, incoming }
}

fn resolve_query_node(g: &Graph, target: &str) -> R<String> {
    if target.trim().is_empty() || target.contains('\0') {
        return Err("target must be a non-empty note path or wiki slug".into());
    }
    let t = py_strip(target).replace('\\', "/");
    if t.starts_with('/') || t.starts_with('~') || t.split('/').any(|p| p == "..") {
        return Err("target must be relative to the vault, without '..'".into());
    }
    let tmd = if t.ends_with(".md") { t.clone() } else { format!("{t}.md") };
    for cand in [t.clone(), tmd.clone(), format!("wiki/pages/{tmd}")] {
        let n = normpath(&cand);
        if g.nodes.contains_key(&n) {
            return Ok(n);
        }
    }
    let s = stem(&t);
    let hits: Vec<&String> = g.order.iter().filter(|r| stem(r) == s).collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => Err(format!("no such node: {target}")),
        _ => Err(format!(
            "ambiguous target {}: matches {}",
            py_repr(target),
            hits.iter().take(5).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
        )),
    }
}

fn int_arg(a: &Map<String, Value>, k: &str, default: i64) -> R<i64> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| "depth and limit must be integers".into()),
    }
}

pub fn neighbors(a: &Map<String, Value>) -> R<String> {
    let direction = a.get("direction").and_then(Value::as_str).unwrap_or("both");
    if !["both", "out", "in"].contains(&direction) {
        return Err("direction must be 'both', 'out', or 'in'".into());
    }
    let depth = int_arg(a, "depth", 1)?.clamp(1, 2);
    let limit = int_arg(a, "limit", 20)?.clamp(1, 50) as usize;
    let g = scan_graph(&central()?);
    let start = resolve_query_node(&g, a.get("target").and_then(Value::as_str).unwrap_or(""))?;
    let (o, i) = (direction != "in", direction != "out");
    let out_e: &[String] = if o { &g.outgoing[&start] } else { &[] };
    let in_e: &[String] = if i { &g.incoming[&start] } else { &[] };
    let item = |p: &str| format!("{{\"path\": {}, \"title\": {}}}", py_str(p, false), py_str(&g.nodes[p].title, false));
    let list = |v: &[String]| v.iter().take(limit).map(|p| item(p)).collect::<Vec<_>>().join(", ");
    let n = &g.nodes[&start];
    let mut s = format!(
        "{{\"node\": {}, \"title\": {}, \"updated\": {}, \"outgoing\": [{}], \"incoming\": [{}]",
        py_str(&start, false),
        py_str(&n.title, false),
        py_str(&n.updated, false),
        list(out_e),
        list(in_e)
    );
    if depth == 2 {
        let hop1: BTreeSet<&String> = out_e.iter().chain(in_e).collect();
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        'outer: for h1 in &hop1 {
            let mut nb: Vec<&String> = Vec::new();
            if o {
                nb.extend(&g.outgoing[*h1]);
            }
            if i {
                nb.extend(&g.incoming[*h1]);
            }
            for h2 in nb {
                if hop1.contains(h2) || *h2 == start || seen.contains(h2) {
                    continue;
                }
                seen.insert(h2.clone());
                items.push(format!(
                    "{{\"path\": {}, \"title\": {}, \"via\": {}}}",
                    py_str(h2, false),
                    py_str(&g.nodes[h2].title, false),
                    py_str(h1, false)
                ));
                if items.len() >= limit {
                    break 'outer;
                }
            }
        }
        s.push_str(&format!(", \"hop2\": [{}]", items.join(", ")));
    }
    s.push('}');
    Ok(s)
}

/// Run one tool by name. Err is a refused request (shown to the model as `error: ...`).
pub fn call(op: &str, a: &Map<String, Value>) -> R<String> {
    match op {
        "context" | "memory_context" => context(a),
        "read" | "memory_read" => {
            let r = read(a)?;
            if let (Ok((name, _)), Some(p)) = (target(a, true), arg_str(a, "path")) {
                log_access(&[format!("{name}/{p}")], "memory_read");
            }
            Ok(r)
        }
        "write" | "memory_write" => write(a),
        "list" | "memory_list" => list(a),
        "find" | "memory_find" => find(a),
        "neighbors" | "memory_neighbors" => neighbors(a),
        other => super::wiki::call(other, a)
            .or_else(|| super::session::call(other, a))
            .or_else(|| super::code_search::call(other, a))
            .unwrap_or_else(|| Err(format!("unknown tool {other}"))),
    }
}

/// Apply `--vault/--personal/--company` overrides; returns the remaining positional args.
pub fn apply_flags(args: &[String]) -> Result<Vec<String>, String> {
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let key = match a.as_str() {
            "--vault" => "AODD_VAULT_REPO",
            "--personal" => "AODD_PERSONAL_ROOT",
            "--company" => "AODD_COMPANY_ROOTS",
            _ => {
                rest.push(a.clone());
                continue;
            }
        };
        let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
        // SAFETY: single-threaded CLI; set before any other code reads the environment.
        unsafe { std::env::set_var(key, v) };
    }
    Ok(rest)
}

pub fn run(args: &[String]) -> i32 {
    let rest = match apply_flags(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("memory notes: {e}");
            return 1;
        }
    };
    let Some(op) = rest.first() else {
        eprintln!("usage: aodd-hooks memory notes <context|read|write|list|find|neighbors|wiki-read|wiki-write|wiki-query|wiki-lint|wiki-queue|search|timeline|get_observations|project_search> [--vault DIR] [JSON args]");
        return 1;
    };
    let a: Map<String, Value> = match rest.get(1).map(|s| serde_json::from_str::<Value>(s)) {
        None => Map::new(),
        Some(Ok(Value::Object(m))) => m,
        _ => {
            eprintln!("memory notes: args must be a JSON object");
            return 1;
        }
    };
    match call(op, &a) {
        Ok(t) => {
            println!("{t}");
            0
        }
        Err(e) => {
            println!("error: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_match_python() {
        assert_eq!(normpath("a/b/../c/./d.md"), "a/c/d.md");
        assert_eq!(py_repr("it's"), "\"it's\"");
        assert_eq!(py_repr("x"), "'x'");
        let h = parse_fts_hit("p/knowledge/a.md:12: [Head] text");
        assert_eq!((h.path.as_str(), h.line, h.heading.as_str(), h.snippet.as_str()), ("p/knowledge/a.md", 12, "Head", "text"));
        assert_eq!(temporal_weight("plans/x.md", "(superseded) y"), 0.7);
    }
}
