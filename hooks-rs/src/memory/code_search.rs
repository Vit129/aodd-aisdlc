//! `project_search`: one call over a project's code (rg text hits + code-graph hits) AND its memory notes.
//! Compact JSON under 2.5 KB. Modes: auto, memory, code, both, all (+ wiki), callers, overview, changed.
//!
//! The code graph is optional: `AODD_CODE_GRAPH_BIN` names a codebase-memory-mcp style binary called as
//! `BIN cli --quiet <tool> <json args>`; unset (or `CODE_SEARCH_BACKEND=none`) = text search only, `graph: unavailable`.
//! `CODE_SEARCH_CACHE` moves the index sidecar dir (default `~/.cache/code-search`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use fancy_regex::Regex;
use serde_json::{json, Map, Value};

use super::notes::{self, casefold, R};
use super::wiki::{self, J};
use super::{clip, read_lossy, resolve, vault};

const MAX_LIMIT: i64 = 20;
const SNIPPET: usize = 200;
const FETCH: usize = 100;
const CAP: usize = 2500;
const SNIP_LINES: i64 = 6;
const REINDEX_GAP: u64 = 600;
const MODES: [&str; 8] = ["auto", "memory", "code", "both", "all", "callers", "overview", "changed"];

static MEMORY_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(decision|decided|why|history|rationale|because|reason|todo|issue|history|previously|agreed)\b|ตัดสินใจ|ทำไม").unwrap()
});
static CODE_SHAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[/\\]|\.\w{1,5}\b|\(\)|\w_\w|[a-z][A-Z]").unwrap());
static CALLERS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:who\s+(?:calls|uses)|callers?\s+of|impact\s+of|blast\s+radius\s+of)\s+`?([\w.$#:]+)`?\s*\??\s*$").unwrap()
});
static TERM_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^0-9a-zA-Z\x{0E00}-\x{0E7F}]+").unwrap());
static RG_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\./(.+?):(\d+):(.*)$").unwrap());
static NORM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_\s]+").unwrap());
static LEAD_INT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+").unwrap());

const STOP: &str = "a an the and or of to for in on at by with from is are was were be been do does did done we you i it its this that \
why how what when where which who whom should would could can will our us my me not so as if then than there \
about into over use used using";

const CODE_EXT: &str = ".F .F03 .F08 .F90 .F95 .astro .bash .c .cc .cls .cpp .cs .cshtml .csproj .css .cu .cuh .cxx .dart .dfm .dm \
.dme .dmf .dmi .dmm .dpk .dpr .ejs .ets .ex .exs .f .f03 .f08 .f90 .f95 .feature .fish .fsproj .go .gradle \
.groovy .gs .h .hcl .hook .hpp .htm .html .inc .java .jl .js .json .jsx .kt .kts .lfm .lpk .lpr .lua .luau \
.m .metal .mjs .mm .pas .php .pp .ps1 .psd1 .psm1 .py .r .razor .rb .resource .rs .scala .scss .sh \
.sln .slnx .sql .sv .svelte .svh .swift .tf .tfvars .toc .toml .trigger .ts .tsx .v .vbproj .vue .xaml \
.yaml .yml .zig";

fn is_code(f: &str) -> bool {
    let name = f.rsplit('/').next().unwrap_or(f);
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => CODE_EXT.split_whitespace().any(|e| *e == name[i..]),
        _ => false,
    }
}

/// Python `str.splitlines()`.
fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && it.peek().map(|x| x.1) == Some('\n') {
                it.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn pystrip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace())
}

pub fn terms(query: &str) -> Vec<String> {
    let q = casefold(query);
    let stop: BTreeSet<&str> = STOP.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    for t in TERM_SPLIT.split(&q).filter_map(Result::ok) {
        if t.chars().count() > 1 && !stop.contains(t) && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    if out.is_empty() { vec![q] } else { out }
}

pub fn pick_mode(query: &str) -> &'static str {
    let code = CODE_SHAPE.is_match(query).unwrap_or(false) || query.split_whitespace().count() == 1;
    let mem = MEMORY_WORDS.is_match(query).unwrap_or(false);
    if code == mem { "both" } else if code { "code" } else { "memory" }
}

// ---- hits -------------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Hit {
    src: &'static str,
    path: String,
    line: i64,
    symbol: Option<String>,
    qn: Option<String>,
    text: Option<String>,
    snip: Option<String>,
}

impl Hit {
    fn new(src: &'static str, path: String, line: i64) -> Self {
        Hit { src, path, line, symbol: None, qn: None, text: None, snip: None }
    }
    fn j(&self) -> J {
        let mut v = vec![("src".to_string(), J::S(self.src.into())), ("path".into(), J::S(self.path.clone())), ("line".into(), J::N(self.line))];
        if let Some(s) = &self.symbol {
            v.push(("symbol".into(), J::S(s.clone())));
        }
        if let Some(s) = &self.qn {
            v.push(("qn".into(), J::S(s.clone())));
        }
        if let Some(s) = &self.text {
            v.push(("text".into(), J::S(s.clone())));
        }
        if let Some(s) = &self.snip {
            v.push(("snip".into(), J::S(s.clone())));
        }
        J::O(v)
    }
}

fn dedupe(hits: Vec<Hit>) -> Vec<Hit> {
    let mut seen = BTreeSet::new();
    hits.into_iter().filter(|h| seen.insert((h.path.clone(), h.line))).collect()
}

// ---- memory side ------------------------------------------------------------------------------------------

fn md_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = super::files_under(dir).into_iter().filter(|p| p.extension().is_some_and(|x| x == "md")).collect();
    v.sort_by(|a, b| a.components().cmp(b.components()));
    v
}

fn note_files(d: &Path) -> Vec<PathBuf> {
    let base = resolve(d);
    let mut all = vec![d.join("INDEX.md")];
    all.extend(md_sorted(&d.join("knowledge")));
    all.extend(md_sorted(&d.join("plans")));
    all.into_iter().filter(|f| f.is_file() && resolve(f).starts_with(&base) && resolve(f) != base).collect()
}

type Side = (Vec<Hit>, usize, Vec<String>, Option<&'static str>);

fn memory(a: &Map<String, Value>, query: &str) -> R<Side> {
    let (name, d) = notes::target(a, true)?;
    let ts = terms(query);
    let mut names = Vec::new();
    if !d.is_dir() {
        return Ok((Vec::new(), 0, names, None));
    }
    struct Note {
        key: (bool, i64, i64, i64),
        score: usize,
        hs: Vec<Hit>,
    }
    let mut ns: Vec<Note> = Vec::new();
    for f in note_files(&d) {
        let rel = f.strip_prefix(&d).unwrap_or(&f).to_string_lossy().into_owned();
        let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        names.push(stem.clone());
        let sname = casefold(&stem).replace('-', " ");
        let fterms: BTreeSet<&String> = ts.iter().filter(|t| sname.contains(t.as_str())).collect();
        let text = read_lossy(&f).unwrap_or_default();
        let lines = splitlines(&text);
        let low: Vec<String> = lines.iter().map(|l| casefold(l)).collect();
        let mut cover = fterms.clone();
        cover.extend(ts.iter().filter(|t| low.iter().any(|l| l.contains(t.as_str()))));
        let score = cover.len();
        if score == 0 {
            continue;
        }
        let mut per: Vec<(usize, usize)> = low.iter().enumerate().map(|(i, l)| (ts.iter().filter(|t| l.contains(t.as_str())).count(), i + 1)).collect();
        per.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
        let density = per.iter().filter(|x| x.0 > 0).count() as i64;
        let mut per: Vec<(usize, usize)> = per.into_iter().filter(|x| x.0 > 0).collect();
        if ts.len() != 1 {
            per.truncate(2);
        }
        let title = lines.iter().find(|l| l.starts_with('#')).map(|l| pystrip(l.trim_start_matches(['#', ' '])).to_string()).unwrap_or_else(|| stem.clone());
        let picks = if per.is_empty() { vec![(0, 1)] } else { per.clone() };
        let hs = picks
            .iter()
            .map(|&(_, n)| {
                let mut h = Hit::new("memory", rel.clone(), n as i64);
                h.text = Some(clip(if per.is_empty() { &title } else { pystrip(lines[n - 1]) }, SNIPPET));
                h
            })
            .collect();
        ns.push(Note { key: (casefold(&stem) == "index", -(fterms.len() as i64), -(score as i64), -density), score, hs });
    }
    let best = ns.iter().map(|n| n.score).max().unwrap_or(0);
    let need = if best >= 2 { 2 } else { 1 };
    let mut ns: Vec<Note> = ns.into_iter().filter(|n| n.score >= need).collect();
    ns.sort_by(|x, y| x.key.cmp(&y.key));
    let out: Vec<Hit> = ns.into_iter().flat_map(|n| n.hs).collect();
    let linked: BTreeSet<String> = out.iter().filter(|h| h.path != "INDEX.md").map(|h| h.path.clone()).collect();
    let out: Vec<Hit> = out
        .into_iter()
        .filter(|h| h.path != "INDEX.md" || !linked.iter().any(|p| h.text.as_deref().unwrap_or("").contains(p.as_str())))
        .collect();
    let mut out = dedupe(out);
    if out.len() < 3 {
        let prefix = format!("{name}/");
        for vh in notes::vector_hits(query, 5, Some(&name), "hybrid") {
            if let Some(p) = vh.path.strip_prefix(&prefix) {
                let mut h = Hit::new("memory", p.to_string(), vh.line);
                h.text = Some(clip(&vh.snippet, SNIPPET));
                out.push(h);
            }
        }
        out = dedupe(out);
    }
    let total = out.len().min(FETCH);
    out.truncate(FETCH);
    Ok((out, total, names, None))
}

// ---- processes --------------------------------------------------------------------------------------------

/// stdout when the command exits 0; Err(()) on spawn failure, timeout or (strict) non-zero exit.
fn run(cmd: &[&str], repo: &Path, timeout: u64, strict: bool) -> Result<String, ()> {
    let mut c = Command::new(cmd[0]);
    c.args(&cmd[1..]).current_dir(repo).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = c.spawn() else { return if strict { Err(()) } else { Ok(String::new()) } };
    let mut out = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() {
            break Some(st);
        }
        if start.elapsed() > Duration::from_secs(timeout) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let bytes = reader.join().unwrap_or_default();
    match status {
        Some(st) if st.success() => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Some(_) | None if strict => Err(()),
        _ => Ok(String::new()),
    }
}

fn graph_bin() -> Option<String> {
    if std::env::var("CODE_SEARCH_BACKEND").is_ok_and(|b| b == "none") {
        return None;
    }
    std::env::var("AODD_CODE_GRAPH_BIN").ok().filter(|b| !b.trim().is_empty())
}

fn key(repo: &Path) -> String {
    resolve(repo).to_string_lossy().trim_start_matches('/').replace('/', "-")
}

/// One graph tool call; Err = backend down. args are (key, value) in call order.
fn cbm(repo: &Path, tool: &str, mut args: Vec<(&str, Value)>) -> Result<Map<String, Value>, ()> {
    let bin = graph_bin().ok_or(())?;
    if !args.iter().any(|(k, _)| *k == "project") {
        args.push(("project", Value::String(key(repo))));
    }
    args.push(("format", Value::String("json".into())));
    let j = J::O(args.into_iter().map(|(k, v)| (k.to_string(), J::V(v))).collect()).dump();
    let out = run(&[&bin, "cli", "--quiet", tool, &j], repo, 30, true)?;
    let s = if out.is_empty() { "{}" } else { &out };
    Ok(serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default())
}

fn lead_int(v: &Value) -> Option<i64> {
    let s = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    LEAD_INT.find(&s).ok().flatten().and_then(|m| m.as_str().parse().ok())
}

fn vstr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

fn rows(v: Option<&Value>) -> Vec<Vec<Value>> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|r| r.as_array().cloned().unwrap_or_default()).collect()).unwrap_or_default()
}

/// (file, name, start line) for each row of a search_graph result.
fn cbm_rows(d: &Map<String, Value>) -> Vec<(String, String, i64)> {
    let mut out = Vec::new();
    for g in d.get("groups").and_then(Value::as_array).cloned().unwrap_or_default() {
        let file = g.get("file").map(vstr).unwrap_or_default();
        for row in rows(g.get("rows")) {
            let ln = if row.len() > 2 { lead_int(&row[2]).unwrap_or(1) } else { 1 };
            out.push((file.clone(), row.first().map(vstr).unwrap_or_default(), ln));
        }
    }
    for row in rows(d.get("rows")) {
        if row.len() > 3 && vstr(&row[1]) != "Section" {
            let name = vstr(&row[0]).rsplit('.').next().unwrap_or("").to_string();
            out.push((vstr(&row[2]), name, lead_int(&row[3]).unwrap_or(1)));
        }
    }
    out
}

fn truthy(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false)) && v.as_str() != Some("") && v.as_array().is_none_or(|a| !a.is_empty()) && v.as_i64() != Some(0)
}

fn graph_query(repo: &Path, query: &str) -> Result<Vec<Hit>, ()> {
    graph_bin().ok_or(())?;
    let esc = fancy_regex::escape(query).into_owned();
    let named = cbm(repo, "search_graph", vec![("query", json!(query)), ("limit", json!(FETCH))])?;
    let body = cbm(repo, "search_code", vec![("pattern", json!(py_re_escape(query, &esc))), ("limit", json!(20))])?;
    let mut qn: HashMap<(String, i64), String> = HashMap::new();
    for r in rows(named.get("rows")) {
        if r.len() > 3 {
            if let Some(n) = lead_int(&r[3]) {
                qn.insert((vstr(&r[2]), n), vstr(&r[0]));
            }
        }
    }
    let mut hits: Vec<Hit> = cbm_rows(&named)
        .into_iter()
        .filter(|(f, _, _)| !f.is_empty())
        .map(|(f, n, ln)| {
            let mut h = Hit::new("graph", f.clone(), ln);
            h.symbol = Some(clip(&n, 60));
            h.qn = Some(qn.get(&(f, ln)).cloned().unwrap_or_default());
            h
        })
        .collect();
    for r in rows(body.get("rows")) {
        if r.len() > 4 && truthy(&r[2]) && vstr(&r[1]) != "Section" {
            let q = vstr(&r[0]);
            let mut h = Hit::new("graph", vstr(&r[2]), lead_int(&r[3]).unwrap_or(1));
            h.symbol = Some(clip(q.rsplit('.').next().unwrap_or(""), 60));
            h.qn = Some(q);
            let at = r[4].as_array().and_then(|a| a.first()).map(vstr).filter(|_| truthy(&r[4])).unwrap_or_else(|| "?".into());
            h.text = Some(format!("body match at line {at}"));
            hits.push(h);
        }
    }
    Ok(hits)
}

/// Python `re.escape`: escapes every char outside [A-Za-z0-9_] that is special.
fn py_re_escape(s: &str, _fallback: &str) -> String {
    let special = "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c";
    s.chars().map(|c| if special.contains(c) { format!("\\{c}") } else { c.to_string() }).collect()
}

fn graph_callers(repo: &Path, sym: &str) -> Result<Vec<Hit>, ()> {
    graph_bin().ok_or(())?;
    let fname = sym.rsplit('.').next().unwrap_or(sym);
    let d = cbm(repo, "trace_path", vec![("function_name", json!(fname)), ("direction", json!("inbound")), ("depth", json!(1))])?;
    let callers = d.get("callers").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for g in callers.get("groups").and_then(Value::as_array).cloned().unwrap_or_default() {
        let pre = g.get("qn_prefix").map(vstr).unwrap_or_default();
        let ns: Vec<String> = rows(g.get("rows")).iter().map(|r| r.first().map(vstr).unwrap_or_default()).collect();
        groups.retain(|(p, _)| *p != pre);
        groups.push((pre, ns));
    }
    let names: BTreeSet<String> = groups.iter().flat_map(|(_, ns)| ns.iter().cloned()).collect();
    let mut hits = Vec::new();
    if !names.is_empty() {
        let pat = format!("^({})$", names.iter().map(|n| py_re_escape(n, "")).collect::<Vec<_>>().join("|"));
        let found = cbm(repo, "search_graph", vec![("name_pattern", json!(pat)), ("limit", json!(FETCH))])?;
        let mut whr: HashMap<(String, String), (String, String)> = HashMap::new();
        for g in found.get("groups").and_then(Value::as_array).cloned().unwrap_or_default() {
            for r in rows(g.get("rows")) {
                let k = (g.get("qn_prefix").map(vstr).unwrap_or_default(), r.first().map(vstr).unwrap_or_default());
                whr.insert(k, (g.get("file").map(vstr).unwrap_or_default(), r.get(2).map(vstr).unwrap_or_default()));
            }
        }
        for (pre, ns) in &groups {
            for n in ns {
                let (f, ln) = whr.get(&(pre.clone(), n.clone())).cloned().unwrap_or_else(|| (pre.rsplit('.').next().unwrap_or("").to_string(), "1".into()));
                let mut h = Hit::new("graph", f, ln.split('-').next().unwrap_or("1").parse().unwrap_or(1));
                h.symbol = Some(clip(n, 60));
                h.text = Some(format!("calls {sym}"));
                hits.push(h);
            }
        }
    }
    Ok(hits)
}

fn snippets(repo: &Path, hits: &mut [Hit], n: usize) {
    let idx: Vec<usize> = hits.iter().enumerate().filter(|(_, h)| h.qn.as_deref().is_some_and(|q| !q.is_empty())).map(|(i, _)| i).take(n).collect();
    for i in idx {
        let q = hits[i].qn.clone().unwrap_or_default();
        let src = cbm(repo, "get_code_snippet", vec![("qualified_name", json!(q)), ("max_lines", json!(SNIP_LINES))])
            .map(|d| d.get("source").map(vstr).unwrap_or_default())
            .unwrap_or_default();
        let src = clip(&src, SNIPPET * 2);
        if !src.is_empty() {
            hits[i].snip = Some(src);
        }
    }
}

fn overview(repo: &Path) -> Result<J, ()> {
    graph_bin().ok_or(())?;
    let d = cbm(repo, "get_architecture", vec![])?;
    if d.is_empty() {
        return Err(());
    }
    let rs = |k: &str| rows(d.get(k).and_then(|x| x.get("rows")));
    let langs: Vec<(String, J)> = {
        let mut v: Vec<(String, J)> = Vec::new();
        for r in rs("languages").into_iter().take(6) {
            let k = r.first().map(vstr).unwrap_or_default();
            v.retain(|(x, _)| *x != k);
            v.push((k, r.get(1).map(|x| J::V(x.clone())).unwrap_or(J::Null)));
        }
        v
    };
    Ok(J::O(vec![
        ("nodes".into(), d.get("total_nodes").map(|x| J::V(x.clone())).unwrap_or(J::Null)),
        ("edges".into(), d.get("total_edges").map(|x| J::V(x.clone())).unwrap_or(J::Null)),
        ("languages".into(), J::O(langs)),
        ("packages".into(), J::A(rs("packages").iter().take(8).map(|r| J::S(format!("{}({})", r.first().map(vstr).unwrap_or_default(), r.get(1).map(vstr).unwrap_or_default()))).collect())),
        ("entry_points".into(), J::A(rs("entry_points").iter().take(6).map(|r| r.get(1).map(|x| J::V(x.clone())).unwrap_or(J::Null)).collect())),
    ]))
}

fn changed(repo: &Path, base: &str) -> Result<J, ()> {
    graph_bin().ok_or(())?;
    let mut args = vec![("max_output_tokens", json!(1500))];
    if !base.is_empty() {
        args.push(("base_branch", json!(base)));
    }
    let mut d = cbm(repo, "detect_changes", args)?;
    if d.is_empty() {
        return Err(());
    }
    let has_files = d.get("changed_files").is_some_and(truthy);
    if !has_files && d.get("changed_total").is_some_and(truthy) {
        let b = d.get("base").filter(|x| truthy(x)).map(vstr).unwrap_or_else(|| "origin/main".into());
        let out = run(&["git", "diff", "--name-only", &b], repo, 10, false).unwrap_or_default();
        d.insert("changed_files".into(), Value::Array(out.split_whitespace().map(|s| json!(s)).collect()));
    }
    let mut seen: Vec<String> = Vec::new();
    for i in d.get("impacted").and_then(Value::as_array).cloned().unwrap_or_default() {
        if let Some(f) = i.get("file").filter(|x| truthy(x)).map(vstr) {
            if !seen.contains(&f) {
                seen.push(f);
            }
        }
    }
    let opt = |k: &str| d.get(k).map(|x| J::V(x.clone())).unwrap_or(J::Null);
    let ch: Vec<J> = d.get("changed_files").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().take(12).map(J::V).collect();
    Ok(J::O(vec![
        ("base".into(), opt("base")),
        ("changed_total".into(), opt("changed_total")),
        ("changed".into(), J::A(ch)),
        ("impacted_total".into(), opt("impacted_total")),
        ("impacted_files".into(), J::A(seen.into_iter().take(12).map(J::S).collect())),
    ]))
}

// ---- index freshness ---------------------------------------------------------------------------------------

fn sidecar(repo: &Path) -> PathBuf {
    let dir = std::env::var_os("CODE_SEARCH_CACHE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/code-search"));
    dir.join(format!("{}.json", key(repo)))
}

fn head(repo: &Path) -> String {
    run(&["git", "rev-parse", "HEAD"], repo, 10, false).unwrap_or_default().trim().to_string()
}

pub fn index(project: &str) -> R<String> {
    let p = PathBuf::from(project);
    let repo = if p.is_absolute() { vault::project_root(&p) } else { vault::personal().unwrap_or_default().join(project) };
    if let Some(v) = vault::repo() {
        if resolve(&repo) == resolve(&v) {
            return Ok("memory vault: code indexing skipped".into());
        }
    }
    let Some(bin) = graph_bin() else { return Ok("backend none: nothing to index".into()) };
    if !repo.is_dir() {
        return Err(format!("unknown project {}", notes::py_repr(project)));
    }
    let arg = J::O(vec![("repo_path".into(), J::S(repo.to_string_lossy().into_owned()))]).dump();
    let out = Command::new(&bin).args(["cli", "--quiet", "index_repository", &arg]).current_dir(&repo).output().map_err(|e| format!("cbm index failed: {e}"))?;
    if !out.status.success() {
        return Err(format!("cbm index failed: {}", clip(String::from_utf8_lossy(&out.stderr).trim(), 200)));
    }
    let h = head(&repo);
    let sc = sidecar(&repo);
    let _ = std::fs::create_dir_all(sc.parent().unwrap_or(Path::new(".")));
    let _ = std::fs::write(&sc, J::O(vec![("head".into(), J::S(h.clone())), ("backend".into(), J::S("cbm".into()))]).dump());
    Ok(format!("indexed {} with cbm at {}", repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), clip(&h, 8)))
}

/// Some(epoch) of the last index; Some(0.0) = not indexed; None = cannot tell.
fn backend_stamp(repo: &Path) -> Option<f64> {
    let d = cbm(repo, "index_status", vec![]).ok()?;
    if let Some(e) = d.get("error").filter(|x| truthy(x)) {
        return if vstr(e).contains("not found") { Some(0.0) } else { None };
    }
    let s = d.get("indexed_at")?.as_str()?.replace('Z', "+00:00");
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&s) {
        return Some(t.timestamp_micros() as f64 / 1e6);
    }
    use chrono::TimeZone;
    let naive = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    chrono::Local.from_local_datetime(&naive).single().map(|t| t.timestamp_micros() as f64 / 1e6)
}

fn code_changed_since(repo: &Path, stamp: f64) -> usize {
    let out = run(&["git", "ls-files", "-co", "--exclude-standard"], repo, 10, false).unwrap_or_default();
    out.lines()
        .filter(|f| is_code(f))
        .filter(|f| {
            std::fs::metadata(repo.join(f))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_some_and(|d| d.as_secs() as f64 > stamp)
        })
        .count()
}

pub fn stale_warning(repo: &Path, need: bool) -> Option<String> {
    graph_bin()?;
    match backend_stamp(repo) {
        Some(s) if s == 0.0 => need.then(|| "not indexed; run index".into()),
        Some(s) => {
            let n = code_changed_since(repo, s);
            (n > 0).then(|| format!("index stale: {n} code files changed since the last index; run index"))
        }
        None => sidecar_warning(repo, need),
    }
}

fn sidecar_warning(repo: &Path, need: bool) -> Option<String> {
    let built = std::fs::read_to_string(sidecar(repo))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| v.get("head").map(vstr).unwrap_or_default());
    let Some(built) = built else { return need.then(|| "not indexed; run index".into()) };
    let h = head(repo);
    if h.is_empty() || built.is_empty() || h.starts_with(&built) || built.starts_with(&h) {
        return None;
    }
    let tag = format!("index stale: built at {}, HEAD {}", clip(&built, 8), clip(&h, 8));
    let Ok(out) = run(&["git", "diff", "--name-only", &built, &h], repo, 10, true) else { return Some(format!("{tag}; run index")) };
    let n = out.lines().filter(|f| is_code(f)).count();
    (n > 0).then(|| format!("{tag}; {n} code files changed; run index"))
}

fn lazy_reindex(repo: &Path) -> Option<String> {
    stale_warning(repo, false)?;
    let sc = sidecar(repo);
    let gate = sc.with_file_name(format!("{}.attempt", sc.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()));
    if let Ok(m) = std::fs::metadata(&gate).and_then(|m| m.modified()) {
        if m.elapsed().map(|e| e.as_secs() < REINDEX_GAP).unwrap_or(true) {
            return None;
        }
    }
    let _ = std::fs::create_dir_all(gate.parent().unwrap_or(Path::new(".")));
    let _ = std::fs::File::create(&gate);
    index(&repo.to_string_lossy()).err().map(|e| format!("reindex failed: {e}"))
}

// ---- code side --------------------------------------------------------------------------------------------

fn rg(repo: &Path, query: &str, word: bool) -> Vec<Hit> {
    let mut cmd = vec!["rg", "-n", "-i", "-F", "--hidden", "--no-heading", "--with-filename", "--max-columns", "300", "-m", "3", "-g", "!.git"];
    if word {
        cmd.push("-w");
    }
    cmd.extend(["--", query, "."]);
    let out = run(&cmd, repo, 30, false).unwrap_or_default();
    let mut hits = Vec::new();
    for line in splitlines(&out) {
        if let Ok(Some(m)) = RG_LINE.captures(line) {
            let t = pystrip(&m[3]);
            if !t.is_empty() {
                let mut h = Hit::new("text", m[1].to_string(), m[2].parse().unwrap_or(0));
                h.symbol = Some(String::new());
                h.text = Some(clip(t, SNIPPET));
                hits.push(h);
            }
        }
        if hits.len() >= FETCH {
            break;
        }
    }
    hits
}

fn norm(x: &str) -> String {
    NORM_RE.replace_all(&casefold(x), "_").into_owned()
}

pub fn callers_target(query: &str, mode: &str) -> Option<String> {
    if let Ok(Some(m)) = CALLERS_RE.captures(query) {
        return Some(m[1].to_string());
    }
    (mode == "callers").then(|| pystrip(query).to_string())
}

fn code(repo: &Path, query: &str, callers: Option<&str>, limit: usize) -> Side {
    let files: Vec<String> = run(&["git", "ls-files"], repo, 10, false).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(String::from).collect();
    let names: Vec<String> = files.iter().map(|f| f.rsplit('/').next().unwrap_or(f).to_string()).collect();
    let mut note = None;
    if let Some(sym) = callers {
        let g = graph_callers(repo, sym).unwrap_or_else(|_| {
            note = Some("unavailable");
            Vec::new()
        });
        let mut hits = dedupe(g.into_iter().chain(rg(repo, sym, true)).collect());
        hits.truncate(FETCH);
        let total = hits.len();
        hits.truncate(limit);
        return (hits, total, names, note);
    }
    let mut text = rg(repo, query, false);
    let graph = graph_query(repo, query).unwrap_or_else(|_| {
        note = Some("unavailable");
        Vec::new()
    });
    if text.len() < 3 {
        let q = norm(query);
        let ts: Vec<String> = terms(query).iter().map(|t| norm(t)).collect();
        for f in &files {
            let n = norm(f);
            if n.contains(&q) || ts.iter().all(|t| n.contains(t.as_str())) {
                let mut h = Hit::new("text", f.clone(), 1);
                h.symbol = Some(clip(f.rsplit('/').next().unwrap_or(f), 60));
                text.push(h);
            }
        }
    }
    let mut both = dedupe(text.into_iter().chain(graph).collect());
    both.truncate(FETCH);
    if both.iter().any(|h| h.line > 1) {
        both.retain(|h| h.line > 1 || h.text.as_deref().is_some_and(|t| !t.is_empty()));
    }
    let t: Vec<Hit> = both.iter().filter(|h| h.src == "text").cloned().collect();
    let g: Vec<Hit> = both.iter().filter(|h| h.src == "graph").cloned().collect();
    let half = limit.div_ceil(2);
    let nt = t.len().min(half.max(limit.saturating_sub(g.len())));
    let mut hits: Vec<Hit> = t.into_iter().take(nt).collect();
    hits.extend(g.into_iter().take(limit.saturating_sub(nt)));
    (hits, both.len(), names, note)
}

// ---- difflib.get_close_matches ----------------------------------------------------------------------------

fn ratio(a: &[char], b: &[char]) -> f64 {
    // b2j with autojunk (Python default) for len(b) >= 200
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (i, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(i);
    }
    if b.len() >= 200 {
        let ntest = b.len() / 100 + 1;
        b2j.retain(|_, v| v.len() <= ntest);
    }
    fn longest(a: &[char], b2j: &HashMap<char, Vec<usize>>, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut bi, mut bj, mut bk) = (alo, blo, 0);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for (i, c) in a.iter().enumerate().take(ahi).skip(alo) {
            let mut new: HashMap<usize, usize> = HashMap::new();
            for &j in b2j.get(c).map(|v| v.as_slice()).unwrap_or(&[]) {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let k = j.checked_sub(1).and_then(|p| j2len.get(&p)).copied().unwrap_or(0) + 1;
                new.insert(j, k);
                if k > bk {
                    (bi, bj, bk) = (i + 1 - k, j + 1 - k, k);
                }
            }
            j2len = new;
        }
        (bi, bj, bk)
    }
    let mut queue = vec![(0, a.len(), 0, b.len())];
    let mut matches = 0;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(a, &b2j, alo, ahi, blo, bhi);
        if k > 0 {
            matches += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    let t = a.len() + b.len();
    if t == 0 { 1.0 } else { 2.0 * matches as f64 / t as f64 }
}

fn close_matches(word: &str, poss: &[String], n: usize, cutoff: f64) -> Vec<String> {
    let b: Vec<char> = word.chars().collect();
    let mut res: Vec<(f64, String)> = Vec::new();
    for x in poss {
        let a: Vec<char> = x.chars().collect();
        let (la, lb) = (a.len(), b.len());
        let rq = if la + lb == 0 { 1.0 } else { 2.0 * la.min(lb) as f64 / (la + lb) as f64 };
        if rq < cutoff {
            continue;
        }
        let mut avail: HashMap<char, i64> = HashMap::new();
        for c in &b {
            *avail.entry(*c).or_default() += 1;
        }
        let mut m = 0;
        for c in &a {
            let e = avail.entry(*c).or_default();
            if *e > 0 {
                m += 1;
            }
            *e -= 1;
        }
        let q = if la + lb == 0 { 1.0 } else { 2.0 * m as f64 / (la + lb) as f64 };
        if q < cutoff {
            continue;
        }
        let r = ratio(&a, &b);
        if r >= cutoff {
            res.push((r, x.clone()));
        }
    }
    res.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal).then(y.1.cmp(&x.1)));
    res.into_iter().take(n).map(|x| x.1).collect()
}

// ---- output -----------------------------------------------------------------------------------------------

fn list_len(j: &J) -> usize {
    match j {
        J::A(v) => v.len(),
        J::V(Value::Array(v)) => v.len(),
        _ => 0,
    }
}

fn pop(j: &mut J) {
    match j {
        J::A(v) => {
            v.pop();
        }
        J::V(Value::Array(v)) => {
            v.pop();
        }
        _ => {}
    }
}

fn set(res: &mut Vec<(String, J)>, k: &str, v: J) {
    match res.iter_mut().find(|(x, _)| x == k) {
        Some(e) => e.1 = v,
        None => res.push((k.into(), v)),
    }
}

/// Serialise under CAP bytes: drop snippets last-first, then trim the longest list.
fn fit(res: &mut Vec<(String, J)>) -> String {
    let dump = |r: &Vec<(String, J)>| J::O(r.iter().map(|(k, v)| (k.clone(), clone_j(v))).collect()).dumps(true);
    let mut out = dump(res);
    while out.len() > CAP {
        let mut dropped = false;
        if let Some((_, J::A(hits))) = res.iter_mut().find(|(k, _)| k == "hits") {
            if let Some(J::O(h)) = hits.iter_mut().rev().find(|h| matches!(h, J::O(o) if o.iter().any(|(k, _)| k == "snip"))) {
                h.retain(|(k, _)| k != "snip");
                dropped = true;
            }
        }
        if !dropped {
            // candidates in order: top-level values, then data's values; the first longest wins
            let mut best: Option<(usize, bool, usize)> = None; // (len, in_data, index)
            for (i, (_, v)) in res.iter().enumerate() {
                let n = list_len(v);
                if n > 0 && best.is_none_or(|b| n > b.0) {
                    best = Some((n, false, i));
                }
            }
            if let Some((_, J::O(data))) = res.iter().find(|(k, _)| k == "data") {
                for (i, (_, v)) in data.iter().enumerate() {
                    let n = list_len(v);
                    if n > 0 && best.is_none_or(|b| n > b.0) {
                        best = Some((n, true, i));
                    }
                }
            }
            let Some((_, in_data, i)) = best else { break };
            if in_data {
                if let Some((_, J::O(data))) = res.iter_mut().find(|(k, _)| k == "data") {
                    pop(&mut data[i].1);
                }
            } else {
                pop(&mut res[i].1);
            }
            set(res, "capped", J::V(Value::Bool(true)));
        }
        out = dump(res);
    }
    out
}

fn clone_j(j: &J) -> J {
    match j {
        J::S(s) => J::S(s.clone()),
        J::N(n) => J::N(*n),
        J::Null => J::Null,
        J::A(v) => J::A(v.iter().map(clone_j).collect()),
        J::O(v) => J::O(v.iter().map(|(k, x)| (k.clone(), clone_j(x))).collect()),
        J::V(v) => J::V(v.clone()),
    }
}

fn int_arg(a: &Map<String, Value>, k: &str, d: i64, msg: &str) -> R<i64> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(d),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)).ok_or_else(|| msg.to_string()),
        Some(Value::String(s)) => pystrip(s).parse().map_err(|_| msg.to_string()),
        Some(Value::Bool(b)) => Ok(*b as i64),
        _ => Err(msg.into()),
    }
}

pub fn search(a: &Map<String, Value>) -> R<String> {
    let mut res = search_res(a)?;
    Ok(fit(&mut res))
}

fn search_res(a: &Map<String, Value>) -> R<Vec<(String, J)>> {
    let query = pystrip(a.get("query").and_then(Value::as_str).unwrap_or("")).to_string();
    let mode = a.get("mode").and_then(Value::as_str).unwrap_or("auto").to_string();
    if !MODES.contains(&mode.as_str()) {
        return Err("mode must be auto, memory, code, both, all, callers, overview or changed".into());
    }
    if query.is_empty() && mode != "overview" && mode != "changed" {
        return Err("query is required".into());
    }
    let snips = int_arg(a, "snippets", 0, "snippets must be an integer")?.clamp(0, 5) as usize;
    let limit = int_arg(a, "limit", 8, "limit must be an integer")?.clamp(1, MAX_LIMIT) as usize;
    let p = a.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()).or_else(|| a.get("project").and_then(Value::as_str)).unwrap_or("").to_string();
    let expanded = match (p.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(h)) if rest.is_empty() || rest.starts_with('/') => format!("{h}{rest}"),
        _ => p.clone(),
    };
    let is_path = Path::new(&expanded).is_absolute();
    let mut targs = Map::new();
    if is_path {
        targs.insert("cwd".into(), json!(p));
    } else {
        targs.insert("project".into(), json!(p));
    }
    let (_, mdir) = notes::target(&targs, true)?;
    let repo = if is_path { vault::project_root(Path::new(&expanded)) } else { vault::personal().unwrap_or_else(|| PathBuf::from("/nonexistent")).join(&p) };
    if !is_path && !mdir.is_dir() && !repo.is_dir() {
        return Err(format!("unknown project {}: no vault notes and no repo", notes::py_repr(&p)));
    }

    if mode == "all" {
        let mut b = a.clone();
        b.insert("mode".into(), json!("both"));
        let mut res = search_res(&b)?;
        fit(&mut res);
        let mut q = Map::new();
        q.insert("q".into(), json!(query));
        q.insert("limit".into(), json!(3));
        match wiki::query_j(&q) {
            Ok(wq) => {
                for k in ["wiki", "vlib"] {
                    if let Some((_, v)) = wq.iter().find(|(x, _)| x == k) {
                        set(&mut res, k, clone_j(v));
                    }
                }
            }
            Err(_) => {
                set(&mut res, "wiki", J::S("unavailable: MemoryError_".into()));
                set(&mut res, "vlib", J::S("unavailable: MemoryError_".into()));
            }
        }
        set(&mut res, "mode", J::S("all".into()));
        return Ok(res);
    }

    if mode == "overview" || mode == "changed" {
        let reindex = if repo.is_dir() { lazy_reindex(&repo) } else { None };
        let data = if mode == "overview" { overview(&repo) } else { changed(&repo, &query) };
        let Ok(data) = data else {
            return Ok(vec![("mode".into(), J::S(mode)), ("graph".into(), J::S("unavailable".into()))]);
        };
        let mut res = vec![("mode".into(), J::S(mode)), ("data".into(), data)];
        if let Some(w) = stale_warning(&repo, true) {
            res.push(("warning".into(), J::S(w)));
        }
        if let Some(r) = reindex {
            res.push(("reindex".into(), J::S(r)));
        }
        return Ok(res);
    }

    let sym = callers_target(&query, &mode);
    let side = |name: &str| -> R<Side> {
        if name == "memory" {
            memory(&targs, &query)
        } else if repo.is_dir() {
            Ok(code(&repo, &query, sym.as_deref(), limit))
        } else {
            Ok((Vec::new(), 0, Vec::new(), None))
        }
    };
    let mut used = if sym.is_some() { "code".to_string() } else if mode == "auto" { pick_mode(&query).to_string() } else { mode.clone() };
    let reindex = if repo.is_dir() && (used.contains("code") || used == "both") { lazy_reindex(&repo) } else { None };
    let mut sides: Vec<String> = if used == "both" { vec!["memory".into(), "code".into()] } else { vec![used.clone()] };
    let mut got: BTreeMap<String, Side> = BTreeMap::new();
    for n in &sides {
        got.insert(n.clone(), side(n)?);
    }
    if mode == "auto" && sym.is_none() && used != "both" && got[&used].0.is_empty() {
        let other = if used == "memory" { "code" } else { "memory" };
        got.insert(other.into(), side(other)?);
        sides.push(other.into());
        used = format!("{used}>{other}");
    }
    let empty: Side = (Vec::new(), 0, Vec::new(), None);
    let (mut mem_h, mem_t) = got.get("memory").map(|s| (s.0.clone(), s.1)).unwrap_or((Vec::new(), 0));
    let (mut code_h, code_t) = got.get("code").map(|s| (s.0.clone(), s.1)).unwrap_or((Vec::new(), 0));
    let mut fuzzy = false;
    if mem_h.is_empty() && code_h.is_empty() {
        for n in &sides {
            let names = &got.get(n).unwrap_or(&empty).2;
            for c in close_matches(&casefold(&query), names, 3, 0.6) {
                fuzzy = true;
                let mut h = Hit::new(if n == "memory" { "memory" } else { "code" }, c, 1);
                h.text = Some("(close name match)".into());
                if n == "memory" { mem_h.push(h) } else { code_h.push(h) }
            }
        }
    }
    let mut hits: Vec<Hit> = if sides.len() == 2 && sides[0] != sides[1] && !mem_h.is_empty() && !code_h.is_empty() {
        let half = limit.div_ceil(2);
        let mut h: Vec<Hit> = mem_h.iter().take(half).cloned().collect();
        h.extend(code_h.iter().take(limit - mem_h.len().min(half)).cloned());
        let room = limit.saturating_sub(h.len());
        h.extend(mem_h.iter().skip(half).take(room).cloned());
        h
    } else {
        (if mem_h.is_empty() { &code_h } else { &mem_h }).iter().take(limit).cloned().collect()
    };
    let total = (if fuzzy { mem_h.len() } else { mem_t }, if fuzzy { code_h.len() } else { code_t });
    if snips > 0 {
        snippets(&repo, &mut hits, snips);
    }
    for h in hits.iter_mut() {
        h.qn = None;
    }
    let mode_out = if sym.is_some() { "callers".to_string() } else { used.clone() };
    let mut res: Vec<(String, J)> = vec![
        ("mode".into(), J::S(mode_out)),
        ("total".into(), J::O(vec![("memory".into(), J::N(total.0 as i64)), ("code".into(), J::N(total.1 as i64))])),
        ("shown".into(), J::N(hits.len() as i64)),
        ("hits".into(), J::A(hits.iter().map(Hit::j).collect())),
    ];
    if let Some(r) = reindex {
        res.push(("reindex".into(), J::S(r)));
    }
    if fuzzy {
        res.push(("fuzzy".into(), J::V(Value::Bool(true))));
    }
    if got.get("code").is_some_and(|s| s.3 == Some("unavailable")) && used.contains("code") {
        res.push(("graph".into(), J::S("unavailable".into())));
    }
    if total.0.max(total.1) >= FETCH {
        res.push(("capped".into(), J::V(Value::Bool(true))));
    }
    if total.0 + total.1 > 2 * hits.len() {
        res.push(("hint".into(), J::S("many more matches; narrow the query".into())));
    }
    let repo_ok = repo.is_dir() && (used.contains("code") || used == "both");
    if repo_ok {
        if let Some(w) = stale_warning(&repo, sym.is_some()) {
            res.push(("warning".into(), J::S(w)));
        }
    }
    Ok(res)
}

pub fn call(op: &str, a: &Map<String, Value>) -> Option<R<String>> {
    Some(match op {
        "project_search" | "project-search" => search(a),
        _ => return None,
    })
}
