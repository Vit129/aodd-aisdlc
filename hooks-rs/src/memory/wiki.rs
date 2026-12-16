//! Knowledge wiki over the vault: agent-written pages in `<vault>/memory-vault/wiki/pages/<slug>.md`.
//! Tools: write / read / query / lint / queue (`wiki_*` in the MCP server, `memory notes wiki-<op>` on the CLI).
//!
//! Page = front matter between `---` lines (one `key: <json>` per line) + markdown body with `[[slug]]` links.
//! Every write is atomic, holds the vault lock, appends `wiki/log.md` and rebuilds `wiki/index.md`.
//!
//! Outside sides are optional commands (unset = reported "unavailable", never an error):
//! - `AODD_WIKI_SOURCES_CMD`: a source library. `CMD list --json` prints `[{"id","title","source"}]`;
//!   `CMD search <q> --json --limit N` prints `{"results": [{"id","title","hits": [{"cite","text"}]}]}`.
//! - `AODD_CODE_CHECK_CMD`: `CMD <project> <symbol>` exits 0 when the symbol exists, 1 when not, else unavailable.
//! - `AODD_WIKI_AFTER_WRITE`: shell command run (best effort) after a write to the vault's own wiki.
//! `WIKI_DIR` moves the wiki root (tests).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{Map, Value};

use super::notes::{self, casefold, central, one_line, R};
use super::{clip, py_str, read_lossy, resolve};

pub const KINDS: [&str; 2] = ["topic", "answer"];
const FIELDS: [&str; 8] = ["title", "kind", "sources", "code", "projects", "created", "updated", "source_ai"];
const MAX_BODY: usize = 20000;
const STALE_DAYS: i64 = 90;

static SLUG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,79}$").unwrap());
static LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]|#]+)(?:[#|][^\]]*)?\]\]").unwrap());
static MD_LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?<!!)\[[^\]\n]*\]\(([^)\s]+)").unwrap());
static CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?ms)^(`{3,}|~{3,}).*?^\1|`[^`\n]*`").unwrap());
static BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\n*<!-- auto:backlinks -->.*?<!-- /auto:backlinks -->\n*").unwrap());
static VLIB_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^vlib:([^@\s]+)").unwrap());
static SCHEME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[a-zA-Z][a-zA-Z0-9+.-]*:|/)").unwrap());

/// Python `json.dumps(v, ensure_ascii=False)` with insertion-ordered objects.
pub enum J {
    S(String),
    N(i64),
    Null,
    A(Vec<J>),
    O(Vec<(String, J)>),
    V(Value),
}

impl J {
    pub fn dump(&self) -> String {
        self.dumps(false)
    }

    /// `compact` = Python `separators=(",", ":")`.
    pub fn dumps(&self, compact: bool) -> String {
        let (item, kv) = if compact { (",", ":") } else { (", ", ": ") };
        match self {
            J::S(s) => py_str(s, false),
            J::N(n) => n.to_string(),
            J::Null => "null".into(),
            J::A(v) => format!("[{}]", v.iter().map(|x| x.dumps(compact)).collect::<Vec<_>>().join(item)),
            J::O(v) => format!("{{{}}}", v.iter().map(|(k, x)| format!("{}{kv}{}", py_str(k, false), x.dumps(compact))).collect::<Vec<_>>().join(item)),
            J::V(v) => dump_value(v, compact),
        }
    }
}

fn dump_value(v: &Value, compact: bool) -> String {
    let (item, kv) = if compact { (",", ":") } else { (", ", ": ") };
    match v {
        Value::String(s) => py_str(s, false),
        Value::Array(a) => format!("[{}]", a.iter().map(|x| dump_value(x, compact)).collect::<Vec<_>>().join(item)),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, x)| format!("{}{kv}{}", py_str(k, false), dump_value(x, compact))).collect::<Vec<_>>().join(item)),
        other => other.to_string(),
    }
}

fn o(pairs: Vec<(&str, J)>) -> J {
    J::O(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Python `str(x)` of a front-matter value.
fn py_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "True".into() } else { "False".into() },
        Some(other) => other.to_string(),
    }
}

fn opt(v: Option<&Value>) -> J {
    v.map(|x| J::V(x.clone())).unwrap_or(J::Null)
}

type Meta = Vec<(String, Value)>;

fn get<'a>(m: &'a Meta, k: &str) -> Option<&'a Value> {
    m.iter().rev().find(|(x, _)| x == k).map(|(_, v)| v)
}

fn str_list(m: &Meta, k: &str) -> Vec<String> {
    match get(m, k) {
        Some(Value::Array(a)) => a.iter().map(|x| py_text(Some(x))).collect(),
        Some(Value::String(s)) => s.chars().map(String::from).collect(),
        _ => Vec::new(),
    }
}

fn truthy_len(m: &Meta, k: &str) -> usize {
    match get(m, k) {
        Some(Value::Array(a)) => a.len(),
        Some(Value::String(s)) => s.chars().count(),
        Some(Value::Object(o)) => o.len(),
        _ => 0,
    }
}

pub fn root() -> R<PathBuf> {
    match std::env::var("WIKI_DIR") {
        Ok(d) if !d.is_empty() => Ok(PathBuf::from(d)),
        _ => Ok(central()?.join("wiki")),
    }
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace())
}

pub fn parse(text: &str) -> (Meta, String) {
    let mut meta = Vec::new();
    if text.starts_with("---\n") && text[4..].contains("\n---\n") {
        let (head, body) = text[4..].split_once("\n---\n").unwrap();
        for line in head.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let v = py_strip(v);
                let val = serde_json::from_str::<Value>(v).unwrap_or_else(|_| Value::String(v.to_string()));
                let k = py_strip(k).to_string();
                meta.retain(|(x, _): &(String, Value)| *x != k);
                meta.push((k, val));
            }
        }
        return (meta, body.trim_start_matches('\n').to_string());
    }
    (meta, text.to_string())
}

fn render(meta: &Meta, body: &str) -> String {
    let head: Vec<String> = FIELDS.iter().filter_map(|k| get(meta, k).map(|v| format!("{k}: {}", dump_value(v, false)))).collect();
    format!("---\n{}\n---\n\n{}\n", head.join("\n"), py_strip(body))
}

fn strip_backlinks(body: &str) -> String {
    py_strip(&BLOCK_RE.replace_all(body, "\n")).to_string()
}

pub fn links(body: &str) -> Vec<String> {
    let clean = CODE_RE.replace_all(&strip_backlinks(body), "").into_owned();
    let set: BTreeSet<String> =
        LINK_RE.captures_iter(&clean).filter_map(Result::ok).map(|c| py_strip(&c[1]).to_string()).collect();
    set.into_iter().collect()
}

pub fn md_links(body: &str) -> Vec<String> {
    let clean = CODE_RE.replace_all(&strip_backlinks(body), "").into_owned();
    let mut out = BTreeSet::new();
    for c in MD_LINK_RE.captures_iter(&clean).filter_map(Result::ok) {
        let t = c[1].split('#').next().unwrap_or("").to_string();
        if t.ends_with(".md") && !SCHEME_RE.is_match(&t).unwrap_or(false) {
            out.insert(t);
        }
    }
    out.into_iter().collect()
}

fn strings(v: Option<&Value>, field: &str) -> R<Vec<String>> {
    let bad = || format!("{field} must be a list of one-line strings");
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x.as_str() {
                Some(s) if !py_strip(s).is_empty() && !s.contains('\n') => Ok(py_strip(s).to_string()),
                _ => Err(bad()),
            })
            .collect(),
        _ => Err(bad()),
    }
}

fn page_path(slug: Option<&Value>) -> R<(String, PathBuf)> {
    match slug.and_then(Value::as_str) {
        Some(s) if SLUG_RE.is_match(s).unwrap_or(false) => Ok((s.to_string(), root()?.join("pages").join(format!("{s}.md")))),
        _ => Err("slug must look like 'rust-port-notes' (a-z, 0-9, '-', max 80)".into()),
    }
}

/// (slug, meta, body) in file-name order, symlinks skipped.
fn pages() -> R<Vec<(String, Meta, String)>> {
    let d = root()?.join("pages");
    let Ok(rd) = fs::read_dir(&d) else { return Ok(Vec::new()) };
    let mut names: Vec<String> = rd
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for n in names {
        let p = d.join(&n);
        if p.is_symlink() || !p.is_file() {
            continue;
        }
        let (m, b) = parse(&read_lossy(&p).unwrap_or_default());
        out.push((n.trim_end_matches(".md").to_string(), m, b));
    }
    Ok(out)
}

fn rglob_md(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            rglob_md(&p, out);
        } else if p.extension().is_some_and(|x| x == "md") {
            out.push(p);
        }
    }
}

/// memory-vault/<project>/knowledge/**/*.md (no _archive, dot or _ projects, wiki, symlinks), by vault path.
fn knowledge_notes() -> R<Vec<(String, Meta, String)>> {
    let c = central()?;
    let Ok(rd) = fs::read_dir(&c) else { return Ok(Vec::new()) };
    let mut projs: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    projs.sort();
    let mut out = Vec::new();
    for proj in projs {
        let name = proj.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !proj.is_dir() || name.starts_with('_') || name.starts_with('.') || name == "wiki" {
            continue;
        }
        let mut files = Vec::new();
        rglob_md(&proj.join("knowledge"), &mut files);
        files.sort_by(|a, b| a.components().cmp(b.components()));
        for f in files {
            if f.is_symlink() || !f.is_file() || f.components().any(|x| x.as_os_str() == "_archive") {
                continue;
            }
            let rel = f.strip_prefix(&c).unwrap_or(&f).to_string_lossy().replace('\\', "/");
            let (m, b) = parse(&read_lossy(&f).unwrap_or_default());
            out.push((rel, m, b));
        }
    }
    Ok(out)
}

fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

pub fn write(a: &Map<String, Value>) -> R<String> {
    let (slug, f) = page_path(a.get("slug"))?;
    let title = one_line(a.get("title"), "title", 120, true)?;
    let kind = match a.get("kind") {
        None | Some(Value::Null) => "topic",
        Some(v) => v.as_str().unwrap_or(""),
    };
    if !KINDS.contains(&kind) {
        return Err(format!("kind must be one of {}", KINDS.join(", ")));
    }
    let source_ai = a.get("source_ai").and_then(Value::as_str).unwrap_or("");
    if !notes::SOURCE_RE.is_match(source_ai).unwrap_or(false) {
        return Err("source_ai must name the AI that wrote this, e.g. claude, codex, agy".into());
    }
    let body = match a.get("body").and_then(Value::as_str) {
        Some(b) if !py_strip(b).is_empty() => b,
        _ => return Err("body is required".into()),
    };
    if body.chars().count() > MAX_BODY {
        return Err(format!("body is longer than {MAX_BODY} chars; split the page"));
    }
    if notes::RAW_CHAT.is_match(body).unwrap_or(false) {
        return Err("looks like a raw chat/prompt transcript; write the distilled page instead".into());
    }
    let sources = strings(a.get("sources"), "sources")?;
    let code = strings(a.get("code"), "code")?;
    let projects = strings(a.get("projects"), "projects")?;
    let mut checks = vec![("title", title.as_str()), ("body", body)];
    checks.extend(sources.iter().map(|s| ("sources", s.as_str())));
    for (field, v) in checks {
        if let Some(why) = notes::scan(v) {
            return Err(format!("{field} refused: {why}"));
        }
    }
    let day = today();
    let r = root()?;
    let op: &str;
    {
        let _l = notes::lock("wiki")?;
        let d = r.join("pages");
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        if resolve(&d).parent() != Some(resolve(&r).as_path()) {
            return Err("wiki/pages resolves outside the wiki dir".into());
        }
        if f.is_symlink() {
            return Err("refusing to write through a symlinked page".into());
        }
        let old = if f.is_file() { parse(&read_lossy(&f).unwrap_or_default()).0 } else { Vec::new() };
        let arr = |v: &[String]| Value::Array(v.iter().cloned().map(Value::String).collect());
        let meta: Meta = vec![
            ("title".into(), Value::String(title.clone())),
            ("kind".into(), Value::String(kind.into())),
            ("sources".into(), arr(&sources)),
            ("code".into(), arr(&code)),
            ("projects".into(), arr(&projects)),
            ("created".into(), get(&old, "created").cloned().unwrap_or(Value::String(day.clone()))),
            ("updated".into(), Value::String(day.clone())),
            ("source_ai".into(), Value::String(source_ai.into())),
        ];
        notes::atomic_write(&f, &render(&meta, &strip_backlinks(body)))?;
        op = if old.is_empty() { "create" } else { "update" };
        let mut log = OpenOptions::new().create(true).append(true).open(r.join("log.md")).map_err(|e| e.to_string())?;
        if log.metadata().map(|m| m.len()).unwrap_or(0) == 0 {
            let _ = log.write_all(b"# Wiki log\n\nAppend-only: date | op | page | ai\n\n");
        }
        let _ = writeln!(log, "- {day} | {op} | [[{slug}]] | {source_ai}");
        rebuild_index()?;
    }
    after_write(&r);
    Ok(format!("{op}d wiki/pages/{slug}.md; log.md appended, index.md rebuilt"))
}

fn after_write(r: &Path) {
    let Ok(cmd) = std::env::var("AODD_WIKI_AFTER_WRITE") else { return };
    if cmd.trim().is_empty() || central().map(|c| resolve(&c.join("wiki")) != resolve(r)).unwrap_or(true) {
        return;
    }
    let _ = Command::new("sh").args(["-c", &cmd]).output();
}

fn rebuild_index() -> R<()> {
    let rows: Vec<String> = pages()?
        .iter()
        .map(|(slug, m, _)| {
            let title = get(m, "title").map(|v| py_text(Some(v))).unwrap_or_else(|| slug.clone());
            let kind = get(m, "kind").map(|v| py_text(Some(v))).unwrap_or_else(|| "topic".into());
            let upd = get(m, "updated").map(|v| py_text(Some(v))).unwrap_or_else(|| "?".into());
            format!("- [[{slug}]] {title} ({kind}; {} sources; updated {upd})", truthy_len(m, "sources"))
        })
        .collect();
    let text = format!("# Wiki index\n\nGenerated by scripts/lib/wiki.py. Do not edit by hand.\n\n{}\n", rows.join("\n"));
    notes::atomic_write(&root()?.join("index.md"), &text)
}

pub fn read(a: &Map<String, Value>) -> R<String> {
    let (slug, f) = page_path(a.get("slug"))?;
    if !f.is_file() {
        return Err(format!("no such page: {slug} (see wiki/index.md)"));
    }
    let t = read_lossy(&f).unwrap_or_default();
    notes::log_access(&[format!("wiki/pages/{slug}.md")], "wiki_read");
    Ok(t)
}

// ---- outside sides ---------------------------------------------------------------------------------------

fn sources_cmd(args: &[&str]) -> Option<Value> {
    let cmd = std::env::var("AODD_WIKI_SOURCES_CMD").ok().filter(|c| !c.trim().is_empty())?;
    let quoted: Vec<String> = args.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect();
    let out = Command::new("sh").args(["-c", &format!("{cmd} {}", quoted.join(" "))]).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

fn vlib_list() -> Option<Vec<Value>> {
    sources_cmd(&["list", "--json"]).and_then(|v| v.as_array().cloned())
}

fn vlib_search(q: &str, limit: usize) -> Option<Vec<Value>> {
    let l = limit.to_string();
    sources_cmd(&["search", q, "--json", "--limit", &l]).and_then(|v| v.get("results").and_then(Value::as_array).cloned())
}

/// Some(exists) or None when no checker answers.
fn code_exists(project: &str, symbol: &str) -> Option<bool> {
    let cmd = std::env::var("AODD_CODE_CHECK_CMD").ok().filter(|c| !c.trim().is_empty())?;
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    match Command::new("sh").args(["-c", &format!("{cmd} {} {}", q(project), q(symbol))]).output().ok()?.status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

fn vid(v: &Value) -> String {
    py_text(v.get("id"))
}

fn cited_vlib(ps: &[(String, Meta, String)]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, m, _) in ps {
        for s in str_list(m, "sources") {
            if let Ok(Some(c)) = VLIB_RE.captures(&s) {
                out.insert(c[1].to_string());
            }
        }
    }
    out
}

fn inbox_items() -> R<Vec<J>> {
    let d = central()?.join("inbox");
    let Ok(rd) = fs::read_dir(&d) else { return Ok(Vec::new()) };
    let mut names: Vec<String> =
        rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".md")).collect();
    names.sort();
    let mut out = Vec::new();
    for n in names {
        let f = d.join(&n);
        if !f.is_file() || f.is_symlink() || n.starts_with('_') {
            continue;
        }
        let (m, body) = parse(&read_lossy(&f).unwrap_or_default());
        let title = match get(&m, "title") {
            Some(v) if truthy(v) => py_text(Some(v)),
            _ => body.lines().find(|l| l.starts_with("# ")).map(|l| py_strip(&l[2..]).to_string()).unwrap_or_else(|| n.trim_end_matches(".md").into()),
        };
        out.push(o(vec![("path", J::S(format!("inbox/{n}"))), ("title", J::S(clip(&title, 160)))]));
    }
    Ok(out)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
    }
}

fn title_of(v: &Value) -> String {
    match v.get("title") {
        Some(t) if truthy(t) => py_text(Some(t)),
        _ => String::new(),
    }
}

pub fn queue(_a: &Map<String, Value>) -> R<String> {
    let inbox = inbox_items()?;
    let n = inbox.len() as i64;
    let Some(items) = vlib_list() else {
        return Ok(o(vec![
            ("vlib", J::S("unavailable".into())),
            ("why", J::S("no source library configured (AODD_WIKI_SOURCES_CMD)".into())),
            ("inbox_pending", J::N(n)),
            ("inbox", J::A(inbox)),
        ])
        .dump());
    };
    let cited = cited_vlib(&pages()?);
    let todo: Vec<J> = items
        .iter()
        .filter(|v| !cited.contains(&vid(v)))
        .map(|v| o(vec![("id", opt(v.get("id"))), ("title", J::S(clip(&title_of(v), 160))), ("source", opt(v.get("source")))]))
        .collect();
    Ok(o(vec![("pending", J::N(todo.len() as i64)), ("items", J::A(todo)), ("inbox_pending", J::N(n)), ("inbox", J::A(inbox))]).dump())
}

fn first_line(body: &str, terms: &[String]) -> String {
    let l = body.lines().find(|l| terms.iter().any(|t| casefold(l).contains(t.as_str()))).map(py_strip).unwrap_or("");
    clip(l, 200)
}

pub fn query(a: &Map<String, Value>) -> R<String> {
    Ok(J::O(query_j(a)?).dump())
}

/// The query result as ordered (key, value) pairs.
pub fn query_j(a: &Map<String, Value>) -> R<Vec<(String, J)>> {
    let q = one_line(a.get("q"), "query", 200, true)?;
    let limit = a.get("limit").and_then(Value::as_i64).unwrap_or(8).max(0) as usize;
    let use_vlib = a.get("vlib").map(truthy).unwrap_or(true);
    let terms: Vec<String> = casefold(&q).split_whitespace().map(String::from).collect();
    let mut scored: Vec<(i64, String, J)> = Vec::new();
    for (slug, m, body) in pages()? {
        let clean = strip_backlinks(&body);
        let title = casefold(&get(&m, "title").map(|v| py_text(Some(v))).unwrap_or_default());
        let low = casefold(&clean);
        let score: i64 = terms.iter().map(|t| 2 * (title.contains(t.as_str()) || slug.contains(t.as_str())) as i64 + low.contains(t.as_str()) as i64).sum();
        if score > 0 {
            let srcs = match get(&m, "sources") {
                Some(Value::Array(x)) => J::V(Value::Array(x.iter().take(3).cloned().collect())),
                _ => J::A(Vec::new()),
            };
            let item = o(vec![("page", J::S(slug.clone())), ("title", opt(get(&m, "title"))), ("line", J::S(first_line(&clean, &terms))), ("sources", srcs)]);
            scored.push((-score, slug, item));
        }
    }
    let mut k_scored: Vec<(i64, String, J)> = Vec::new();
    for (rel, m, body) in knowledge_notes()? {
        let clean = strip_backlinks(&body);
        let proj = rel.split('/').next().unwrap_or("").to_string();
        let stem = Path::new(&rel).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let raw_title = match get(&m, "title") {
            Some(v) if truthy(v) => py_text(Some(v)),
            _ => stem,
        };
        let (title, low, rl) = (casefold(&raw_title), casefold(&clean), casefold(&rel));
        let score: i64 = terms.iter().map(|t| 2 * (title.contains(t.as_str()) || rl.contains(t.as_str())) as i64 + low.contains(t.as_str()) as i64).sum();
        if score > 0 {
            let item = o(vec![
                ("path", J::S(rel.clone())),
                ("project", J::S(proj)),
                ("title", J::S(raw_title)),
                ("line", J::S(first_line(&clean, &terms))),
                ("updated", opt(get(&m, "updated"))),
            ]);
            k_scored.push((-score, rel, item));
        }
    }
    scored.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    k_scored.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    let mut out: Vec<(&str, J)> = vec![
        ("wiki", J::A(scored.into_iter().take(limit).map(|x| x.2).collect())),
        ("knowledge", J::A(k_scored.into_iter().take(limit).map(|x| x.2).collect())),
    ];
    if use_vlib {
        out.push((
            "vlib",
            match vlib_search(&q, limit) {
                Some(rs) => J::A(
                    rs.iter()
                        .map(|r| {
                            let hits = r.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
                            o(vec![
                                ("id", opt(r.get("id"))),
                                ("title", J::S(clip(&title_of(r), 120))),
                                ("hits", J::A(hits.iter().map(|h| o(vec![("cite", opt(h.get("cite"))), ("text", J::S(clip(&py_text(h.get("text")), 200)))])).collect())),
                            ])
                        })
                        .collect(),
                ),
                None => J::S("unavailable".into()),
            },
        ));
    }
    Ok(out.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn vault_link_ok(c: &Path, target: &str) -> bool {
    let rel = if target.ends_with(".md") { target.to_string() } else { format!("{target}.md") };
    let base = resolve(c);
    let p = resolve(&c.join(rel));
    p.starts_with(&base) && p != base && p.is_file()
}

fn norm(p: &Path) -> String {
    notes::normpath(&p.to_string_lossy())
}

pub fn lint(a: &Map<String, Value>) -> R<String> {
    let stale_days = a.get("stale_days").and_then(Value::as_i64).unwrap_or(STALE_DAYS);
    let c = central()?;
    let pdir = root()?.join("pages");
    let ps = pages()?;
    let know = knowledge_notes()?;
    let mut by_stem: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (rel, _, _) in &know {
        let stem = Path::new(rel).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        by_stem.entry(stem).or_default().push(rel.clone());
    }
    let today_s = a.get("today").and_then(Value::as_str).map(String::from).unwrap_or_else(today);
    let today_d = chrono::NaiveDate::parse_from_str(&today_s, "%Y-%m-%d").map_err(|_| "today must be YYYY-MM-DD".to_string())?;
    let slugs: BTreeSet<&str> = ps.iter().map(|p| p.0.as_str()).collect();
    let page = |s: &str| ps.iter().find(|p| p.0 == s).unwrap();
    let mut inbound: BTreeMap<&str, i64> = slugs.iter().map(|s| (*s, 0)).collect();
    let mut outl: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (mut broken, mut stale) = (Vec::new(), Vec::new());
    let pnorm = norm(&pdir);
    for (slug, m, body) in &ps {
        let set = outl.entry(slug.clone()).or_default();
        for t in links(body) {
            if slugs.contains(t.as_str()) {
                if t != *slug {
                    *inbound.get_mut(t.as_str()).unwrap() += 1;
                    set.insert(t);
                }
            } else if t.contains('/') && vault_link_ok(&c, &t) {
                set.insert(t);
            } else if !t.contains('/') && by_stem.get(Path::new(&t).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default().as_str()).is_some_and(|v| v.len() == 1) {
                let st = Path::new(&t).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                set.insert(by_stem[&st][0].clone());
            } else {
                broken.push(o(vec![("page", J::S(slug.clone())), ("link", J::S(t))]));
            }
        }
        for t in md_links(body) {
            let rel = notes::normpath(&format!("{pnorm}/{t}"));
            let rp = Path::new(&rel);
            let st = rp.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let parent = rp.parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let cn = norm(&c);
            if parent == pnorm && slugs.contains(st.as_str()) {
                if st != *slug {
                    *inbound.get_mut(st.as_str()).unwrap() += 1;
                    set.insert(st);
                }
            } else if rel.strip_prefix(&format!("{cn}/")).is_some_and(|r| vault_link_ok(&c, r)) {
                set.insert(t);
            } else {
                broken.push(o(vec![("page", J::S(slug.clone())), ("link", J::S(t))]));
            }
        }
        let upd = get(m, "updated");
        let fresh = chrono::NaiveDate::parse_from_str(&py_text(upd), "%Y-%m-%d").ok().map(|d| (today_d - d).num_days() <= stale_days);
        if fresh != Some(true) {
            stale.push(o(vec![("page", J::S(slug.clone())), ("updated", opt(upd))]));
        }
    }
    let orphans: Vec<J> = inbound
        .iter()
        .filter(|(s, n)| **n == 0 && ps.len() > 1 && get(&page(s).1, "kind").and_then(Value::as_str) != Some("answer"))
        .map(|(s, _)| J::S(s.to_string()))
        .collect();
    let (missing, uningested) = match vlib_list() {
        Some(items) => {
            let ids: BTreeSet<String> = items.iter().map(vid).collect();
            let cited = cited_vlib(&ps);
            let mut miss = Vec::new();
            for (slug, m, _) in &ps {
                for s in str_list(m, "sources") {
                    if let Ok(Some(cap)) = VLIB_RE.captures(&s) {
                        if !ids.contains(&cap[1]) {
                            miss.push(o(vec![("page", J::S(slug.clone())), ("source", J::S(s.clone()))]));
                        }
                    }
                }
            }
            (J::A(miss), J::A(ids.difference(&cited).map(|s| J::S(s.clone())).collect()))
        }
        None => (J::S("unavailable".into()), J::S("unavailable".into())),
    };
    let dead = (|| {
        let mut v = Vec::new();
        for (slug, m, _) in &ps {
            for r in str_list(m, "code") {
                let (proj, sym) = r.split_once(':').unwrap_or((&r, ""));
                if sym.is_empty() || !code_exists(proj, sym)? {
                    v.push(o(vec![("page", J::S(slug.clone())), ("ref", J::S(r.clone()))]));
                }
            }
        }
        Some(J::A(v))
    })()
    .unwrap_or(J::S("unavailable".into()));
    let srcs: BTreeMap<&str, BTreeSet<String>> = ps
        .iter()
        .map(|(s, m, _)| {
            (s.as_str(), str_list(m, "sources").into_iter().map(|x| VLIB_RE.captures(&x).ok().flatten().map(|c| c[1].to_string()).unwrap_or(x)).collect())
        })
        .collect();
    let names: Vec<&str> = slugs.iter().copied().collect();
    let is_answer = |s: &str| get(&page(s).1, "kind").and_then(Value::as_str) == Some("answer");
    let mut cands = Vec::new();
    for (i, x) in names.iter().enumerate() {
        for y in &names[i + 1..] {
            if (is_answer(x) && outl[*x].contains(*y)) || (is_answer(y) && outl[*y].contains(*x)) {
                continue;
            }
            let mut why = Vec::new();
            if let Some(sh) = srcs[x].intersection(&srcs[y]).next() {
                why.push(format!("share source {sh}"));
            }
            let common = outl[*x].intersection(&outl[*y]).count();
            if common >= 2 {
                why.push(format!("share {common} links"));
            }
            if !why.is_empty() {
                cands.push(o(vec![("pages", J::A(vec![J::S(x.to_string()), J::S(y.to_string())])), ("why", J::S(why.join("; ")))]));
            }
        }
    }
    Ok(o(vec![
        ("pages", J::N(ps.len() as i64)),
        ("knowledge_nodes", J::N(know.len() as i64)),
        ("orphans", J::A(orphans)),
        ("broken_links", J::A(broken)),
        ("missing_sources", missing),
        ("uningested", uningested),
        ("stale", J::A(stale)),
        ("dead_code_refs", dead),
        ("contradiction_candidates", J::A(cands)),
    ])
    .dump())
}

pub fn call(op: &str, a: &Map<String, Value>) -> Option<R<String>> {
    Some(match op {
        "wiki-write" | "wiki_write" => write(a),
        "wiki-read" | "wiki_read" => read(a),
        "wiki-query" | "wiki_query" => query(a),
        "wiki-lint" | "wiki_lint" => lint(a),
        "wiki-queue" | "wiki_queue" => queue(a),
        _ => return None,
    })
}

