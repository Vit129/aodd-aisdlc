//! UserPromptSubmit: surface up to 3 relevant memory pointers. Port of memory-recall.py.
//! Searches knowledge/*.md under every memory root, the repo's agent-memory/, AODD_RECALL_EXTRA files
//! and the Claude auto-memory notes. A candidate needs >= 2 matched keywords. Each hit is shown once per session.

use fancy_regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use super::{clen, clip, files_under, is_md, py_str, read_lossy, stdin_json};
use crate::paths;

const MAX_HITS: usize = 3;
const MAX_LINE: usize = 170;
const MAX_GIST: usize = 200;
const MIN_MATCHED_KEYWORDS: usize = 2;
const MAX_KEYWORDS: usize = 15;

const STOP: &[&str] = &[
    "this", "that", "with", "from", "have", "what", "when", "where", "which", "would", "could", "should", "about",
    "there", "their", "them", "then", "than", "into", "over", "also", "just", "like", "need", "want", "make", "does",
    "doesn't", "dont", "done", "please", "check", "look", "show", "tell", "give", "take", "more", "most", "some",
    "any", "all", "not", "but", "and", "for", "the", "are", "was", "were", "has", "had", "can", "will", "let", "see",
    "use", "used", "using", "new", "old", "now", "still", "again", "file", "files", "code", "work", "task",
    "something", "anything", "everything", "nothing", "today", "tomorrow", "yesterday", "different", "whatever",
    "otherwise", "important", "understand", "explain", "clearer", "variable",
];

const THAI_STOP: &[&str] = &[
    "สวัสดี", "ครับ", "ค่ะ", "นะคะ", "นะ", "หน่อย", "ช่วย", "ทำ", "การ", "ความ", "ได้", "ให้", "ไป", "มา", "ที่", "ใน",
    "ของ", "จาก", "กับ", "โดย", "ตาม", "เพื่อ", "และ", "หรือ", "ถ้า", "แต่", "เป็น", "อยู่", "คือ", "มี", "จะ", "ไม่",
    "ก็", "แล้ว", "อีก", "บ้าง", "กัน", "ไว้", "ด้วย", "ต้อง", "อยาก", "ขอ", "ลอง", "ดู", "เรื่อง", "ทั้งหมด", "ตอน",
    "เมื่อ", "ใด", "ใคร", "ไหม", "ไหน", "ทำไม", "อย่างไร", "ยังไง", "อะไร", "มาก", "น้อย", "ทุก", "แบบ", "ช่วยหน่อย",
    "ช่วยดู", "ช่วยทำ", "ขอบคุณ", "รบกวน", "ครับผม", "ทำยังไง", "เป็นยังไง", "อะไรบ้าง", "นิดหน่อย", "ตอนนี้",
];
const THAI_PREFIXES: &[&str] = &["การ", "ความ", "ระบบ", "แผน", "ข้อมูล", "วิเคราะห์"];
const THAI_FILLERS: &[&str] = &["ช่วยดู", "ช่วยทำ", "ลองดู", "ขอถาม", "ช่วยเช็ค", "ช่วยตรวจ", "ช่วย", "ลอง", "ขอ"];

static WORD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z0-9_./-]{3,}").unwrap());
static MACHINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*<(system-reminder|task-notification|local-command|command-)").unwrap());
static CASE_ROW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\|\s*[`*]*([A-Za-z][A-Za-z0-9]*[-_][A-Za-z0-9_-]+)[`*]*\s*\|").unwrap());
static HEADING_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^##\s+").unwrap());
static DESC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^description:\s*(.+)$").unwrap());
static FRONTMATTER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\A---\n.*?\n---\n").unwrap());
static APPLY_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\**how to apply:?\**:?\s*").unwrap());

pub struct Hit {
    pub score: usize,
    pub path: PathBuf,
    pub anchor: String,
    pub line: String,
}

pub fn run() -> i32 {
    let Some(data) = stdin_json() else { return 0 };
    let board_note = crate::board_changes::check(&data, "claude");
    let mut parts: Vec<String> = Vec::new();

    if env::var("MEMORY_RECALL").as_deref() != Ok("0") {
        let prompt = data.get("prompt").and_then(Value::as_str).unwrap_or("");
        let cwd = data
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| env::current_dir().unwrap_or_default());
        let sid = data.get("session_id").and_then(Value::as_str);
        let hits = unseen_hits(recall(prompt, &cwd, None), sid);
        if !hits.is_empty() {
            log_hits(&hits, sid.unwrap_or(""));
            let lines: Vec<String> = hits
                .iter()
                .map(|h| {
                    let shown = h.path.to_string_lossy().replace(&paths::user_home().to_string_lossy().into_owned(), "~");
                    let anchor = if h.anchor.is_empty() { String::new() } else { format!("#{}", h.anchor) };
                    format!("- {shown}{anchor}: {}", h.line)
                })
                .collect();
            parts.push(format!(
                "Possibly relevant memory (gist inline; apply it if it fits, open the file only for detail; ignore if not):\n{}",
                lines.join("\n")
            ));
        }
    }

    if let Some(bn) = board_note {
        parts.push(bn);
    }
    if parts.is_empty() {
        return 0;
    }
    let ctx = parts.join("\n\n");
    println!(
        "{{\"hookSpecificOutput\": {{\"hookEventName\": \"UserPromptSubmit\", \"additionalContext\": {}}}}}",
        py_str(&ctx, true)
    );
    0
}

/// Usage counts for scripts/skill_learning_report.py. Never blocks the prompt.
fn log_hits(hits: &[Hit], sid: &str) {
    let log = env::var_os("MEMORY_RECALL_LOG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::state().join("recall-hits.jsonl"));
    let files: Vec<String> = hits.iter().map(|h| py_str(&h.path.to_string_lossy(), true)).collect();
    let t = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let line = format!(
        "{{\"t\": {}, \"sid\": {}, \"files\": [{}]}}\n",
        py_str(&t, true),
        py_str(sid, true),
        files.join(", ")
    );
    if let Some(parent) = log.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log) {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn is_machine_or_pasted(prompt: &str) -> bool {
    MACHINE_RE.is_match(prompt).unwrap_or(false) || keywords(prompt, None).len() > MAX_KEYWORDS
}

/// Latin identifier tokens >= 4 chars and Thai terms >= 3 chars, minus stopwords. Deduplicated, in order.
pub fn keywords(prompt: &str, cap: Option<usize>) -> Vec<String> {
    let low = prompt.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for m in WORD_RE.find_iter(&low).flatten() {
        let w = m.as_str().trim_matches(|c| "./-_".contains(c));
        if clen(w) >= 4 && !STOP.contains(&w) && !out.iter().any(|o| o == w) {
            out.push(w.to_string());
        }
    }
    for tw in extract_thai_tokens(prompt) {
        if !out.contains(&tw) {
            out.push(tw);
        }
    }
    if let Some(n) = cap {
        out.truncate(n);
    }
    out
}

/// Maximal runs of Thai script (U+0E00..U+0E7F), as `re.findall(r"[฀-๿]+")` returns them.
fn thai_blocks(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match (('\u{0e00}'..='\u{0e7f}').contains(&c), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(&text[s..i]);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out
}

fn extract_thai_tokens(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for block in thai_blocks(text) {
        if THAI_STOP.contains(&block) || clen(block) < 3 {
            continue;
        }
        let mut cleaned = block.to_string();
        for f in THAI_FILLERS {
            if cleaned.starts_with(f) && clen(&cleaned) > clen(f) {
                let sub = cleaned[f.len()..].to_string();
                if THAI_STOP.contains(&sub.as_str()) {
                    cleaned.clear();
                    break;
                }
                if clen(&sub) >= 3 {
                    cleaned = sub;
                    break;
                }
            }
        }
        if cleaned.is_empty() || THAI_STOP.contains(&cleaned.as_str()) || clen(&cleaned) < 3 {
            continue;
        }
        if !tokens.contains(&cleaned) {
            tokens.push(cleaned.clone());
        }
        for p in THAI_PREFIXES {
            if cleaned.starts_with(p) && clen(&cleaned) > clen(p) + 2 {
                let sub = cleaned[p.len()..].to_string();
                if !THAI_STOP.contains(&sub.as_str()) && clen(&sub) >= 3 && !tokens.contains(&sub) {
                    tokens.push(sub);
                }
            }
        }
    }
    tokens
}

fn extra_globs() -> Vec<String> {
    env::var("AODD_RECALL_EXTRA")
        .unwrap_or_default()
        .split(':')
        .filter(|g| !g.is_empty())
        .map(str::to_string)
        .collect()
}

/// `pathlib.Path.match` semantics for a glob: the last components of `path` match `g`, or `*/g` matches the path.
pub fn glob_match(path: &Path, g: &str) -> bool {
    let Ok(whole) = glob::Pattern::new(&format!("*/{g}")) else { return false };
    let Ok(pat) = glob::Pattern::new(g) else { return false };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let depth = g.split('/').filter(|s| !s.is_empty()).count();
    let tail: Vec<String> = path.iter().rev().take(depth).map(|c| c.to_string_lossy().into_owned()).collect();
    let tail = tail.iter().rev().cloned().collect::<Vec<_>>().join("/");
    pat.matches(&name) || pat.matches(&tail) || whole.matches(&path.to_string_lossy())
}

pub fn is_recall_extra(path: &Path) -> bool {
    if path.parent().and_then(Path::file_name).is_some_and(|n| n == "knowledge") {
        return false;
    }
    extra_globs().iter().any(|g| glob_match(path, g))
}

/// Split at each "\n## " boundary, keeping the "## " on the chunk it starts (Python `re.split(r"\n(?=## )")`).
fn split_sections(text: &str) -> Vec<String> {
    text.split("\n## ")
        .enumerate()
        .map(|(i, part)| if i == 0 { part.to_string() } else { format!("## {part}") })
        .collect()
}

fn first_line_head(chunk: &str) -> String {
    chunk.trim().lines().next().map(|l| clip(l, 60)).unwrap_or_default()
}

fn heading_anchor(head: &str) -> String {
    head.trim_start_matches(['#', ' ']).trim().to_string()
}

/// (anchor, text) chunks of one file: table rows or `## ` sections for extra files, `## ` for knowledge/, whole file otherwise.
pub fn sections(path: &Path) -> Vec<(String, String)> {
    let Some(text) = read_lossy(path) else { return Vec::new() };
    if is_recall_extra(path) {
        let rows: Vec<(String, String)> = text
            .lines()
            .filter_map(|line| {
                let caps = CASE_ROW_RE.captures(line).ok().flatten()?;
                let id = caps.get(1)?.as_str().to_string();
                Some((id, line.trim().to_string()))
            })
            .collect();
        if !rows.is_empty() {
            return rows;
        }
        if HEADING_RE.is_match(&text).unwrap_or(false) {
            return split_sections(&text)
                .into_iter()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .map(|c| {
                    let head = first_line_head(&c);
                    let anchor = if head.starts_with("## ") { heading_anchor(&head) } else { String::new() };
                    (anchor, c)
                })
                .collect();
        }
        return vec![(String::new(), text)];
    }
    if path.parent().and_then(Path::file_name).is_some_and(|n| n == "knowledge") {
        return split_sections(&text)
            .into_iter()
            .map(|c| (heading_anchor(&first_line_head(&c)), c))
            .collect();
    }
    vec![(String::new(), text)]
}

/// Description: the `description:` frontmatter field, else the first non-heading line, prefixed with the section anchor.
pub fn describe(text: &str, anchor: &str) -> String {
    if let Some(caps) = DESC_RE.captures(text).ok().flatten() {
        if let Some(m) = caps.get(1) {
            return m.as_str().trim().to_string();
        }
    }
    let first = text
        .lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(str::trim)
        .unwrap_or("");
    let t = text.trim();
    if t.starts_with('|') && !t.contains('\n') {
        return first.to_string();
    }
    if anchor.is_empty() { first.to_string() } else { format!("[{anchor}] {first}") }
}

/// One body line beyond the description. Prefers the note's "How to apply" line.
pub fn gist(text: &str, shown: &str) -> String {
    let body = FRONTMATTER_RE.replace(text, "");
    let lines: Vec<&str> = body
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '*', ' ']).trim())
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with(['#', '|', '<'])
                && !l.starts_with("```")
                && !shown.contains(&clip(l, 60))
        })
        .collect();
    let apply = lines.iter().find(|l| l.to_lowercase().contains("how to apply")).copied().unwrap_or("");
    let pick = if apply.is_empty() { lines.first().copied().unwrap_or("") } else { apply };
    APPLY_PREFIX_RE.replace(pick, "").into_owned()
}

/// Candidate files for `cwd`: knowledge/ of each root, extra globs, the repo's agent-memory/, Claude auto-memory.
pub fn candidates(cwd: &Path) -> Vec<PathBuf> {
    let proj = paths::project(Some(cwd));
    let mut roots: Vec<PathBuf> = paths::memory_dirs().into_iter().flat_map(|m| [m.clone(), m.join(&proj)]).collect();
    let here = super::resolve(cwd);
    let local = here
        .ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| here.clone());
    if local.join("agent-memory").is_dir() {
        roots.push(local.join("agent-memory"));
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in &roots {
        let knowledge = r.join("knowledge");
        if knowledge.is_dir() {
            for p in files_under(&knowledge).into_iter().filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_md)) {
                if seen.insert(super::resolve(&p)) {
                    out.push(p);
                }
            }
        }
        for g in extra_globs() {
            let mut matched: Vec<PathBuf> = glob::glob(&format!("{}/{g}", r.display()))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|p| p.is_file())
                .collect();
            matched.sort();
            for p in matched {
                if seen.insert(super::resolve(&p)) {
                    out.push(p);
                }
            }
        }
    }

    // Claude Code's project dir naming: every '/' and '.' becomes '-'.
    let home = paths::claude_home();
    let mut slugs: Vec<String> = [home.to_string_lossy().into_owned(), cwd.to_string_lossy().into_owned()]
        .iter()
        .map(|s| s.replace(['/', '.'], "-"))
        .collect();
    slugs.dedup();
    for s in slugs {
        let dir = home.join("projects").join(s).join("memory");
        if dir.is_dir() {
            let mut notes: Vec<PathBuf> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| is_md(n) && n != "MEMORY.md"))
                .collect();
            notes.sort();
            out.extend(notes);
        }
    }
    out
}

/// Hits for `prompt`, best first. `limit` None returns all of them.
pub fn recall(prompt: &str, cwd: &Path, limit: Option<usize>) -> Vec<Hit> {
    if is_machine_or_pasted(prompt) {
        return Vec::new();
    }
    let kws = keywords(prompt, Some(20));
    if kws.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for path in candidates(cwd) {
        for (anchor, text) in sections(&path) {
            let low = text.to_lowercase();
            let matched = kws.iter().filter(|k| low.contains(k.as_str())).count();
            if matched < MIN_MATCHED_KEYWORDS {
                continue;
            }
            let d = describe(&text, &anchor);
            let g = gist(&text, &d);
            let mut line = clip(&d, MAX_LINE);
            if !g.is_empty() {
                line.push_str(&format!(" | gist: {}", clip(&g, MAX_GIST)));
            }
            hits.push(Hit { score: matched, path: path.clone(), anchor, line });
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score));
    if let Some(n) = limit {
        hits.truncate(n);
    }
    hits
}

fn hit_key(h: &Hit) -> String {
    let resolved = super::resolve(&h.path).to_string_lossy().into_owned();
    serde_json::to_string(&(resolved, &h.anchor)).unwrap_or_default()
}

/// Hits not yet shown in this session (state file per session). Unavailable state never blocks recall.
pub fn unseen_hits(hits: Vec<Hit>, session_id: Option<&str>) -> Vec<Hit> {
    if hits.is_empty() {
        return hits; // no hit: no seen-state file to write (keeps a no-vault prompt write-free)
    }
    let Some(sid) = session_id.filter(|s| !s.is_empty()) else {
        return hits.into_iter().take(MAX_HITS).collect();
    };
    // shortcut: sha1 file name instead of the Python sha256 (no new crate); the only effect is that
    // sessions recalled before the switch may be shown their hits once more. no-trigger
    let file = paths::state().join("memory-recall").join(format!("{}.json", paths::sha1_hex(sid.as_bytes())));
    let seen: HashSet<String> = read_lossy(&file)
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default();
    let keys: Vec<String> = hits.iter().map(hit_key).collect();
    let fresh: Vec<usize> = (0..hits.len()).filter(|&i| !seen.contains(&keys[i])).take(MAX_HITS).collect();

    let mut all = seen;
    all.extend(fresh.iter().map(|&i| keys[i].clone()));
    let mut list: Vec<String> = all.into_iter().collect();
    list.sort();
    let saved = file
        .parent()
        .map(fs::create_dir_all)
        .transpose()
        .and_then(|_| fs::write(&file, serde_json::to_string(&list).unwrap_or_default()));
    if saved.is_err() {
        return hits.into_iter().take(MAX_HITS).collect();
    }
    hits.into_iter()
        .enumerate()
        .filter(|(i, _)| fresh.contains(i))
        .map(|(_, h)| h)
        .collect()
}
