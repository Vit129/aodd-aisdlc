//! `aodd-hooks memory mcp [--vault DIR] [--personal DIR] [--company DIRS] [--profile full|lean|core] [--tools CSV]`:
//! the `memory` MCP server (stdio, newline-delimited JSON-RPC) for the shared project notes. Any MCP client
//! (Claude Code, Codex, agy) points at this command; the vault comes from `--vault` or `AODD_VAULT_REPO`.
//!
//! `--fallback CMD` (shell command of another stdio MCP server, started on first use): tools this server does
//! not have are listed from it and forwarded to it unchanged, so a client needs one `memory` entry while the
//! rest of a vault's tools are still served elsewhere. Own tools always win on a name clash.

use std::io::{self, BufRead, Write};

use serde_json::{json, Map, Value};

use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use super::{notes, wiki};

const OWN: [&str; 15] = [
    "search", "timeline", "get_observations", "project_search",
    "memory_context", "memory_read", "memory_find", "memory_neighbors", "memory_list", "memory_write",
    "wiki_queue", "wiki_read", "wiki_write", "wiki_query", "wiki_lint",
];

const CORE_TOOLS: [&str; 5] = [
    "memory_context", "memory_read", "memory_find", "memory_write", "wiki_read",
];

const LEAN_TOOLS: [&str; 8] = [
    "memory_context", "memory_read", "memory_find", "memory_write", "wiki_read",
    "memory_list", "wiki_query", "wiki_write",
];

const USAGE: &str = "usage: aodd-hooks memory mcp [--vault DIR] [--personal DIR] [--company DIRS] [--profile full|lean|core] [--tools CSV] [--fallback CMD]";

fn profile_tools(profile: &str) -> Result<Option<Vec<String>>, String> {
    match profile.trim().to_ascii_lowercase().as_str() {
        "" | "full" => Ok(None),
        "lean" => Ok(Some(LEAN_TOOLS.iter().map(|s| (*s).to_string()).collect())),
        "core" => Ok(Some(CORE_TOOLS.iter().map(|s| (*s).to_string()).collect())),
        other => Err(format!("unknown profile '{other}'\n{USAGE}")),
    }
}

fn parse_tools_csv(csv: &str) -> Vec<String> {
    csv.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// The fallback MCP server: a child process spoken to in newline-delimited JSON-RPC.
pub struct Fallback {
    cmd: String,
    proc: Option<(Child, ChildStdin, Receiver<String>)>,
    next_id: i64,
}

impl Fallback {
    pub fn new(cmd: String) -> Self {
        Fallback { cmd, proc: None, next_id: 0 }
    }

    fn start(&mut self) -> bool {
        if self.proc.is_some() {
            return true;
        }
        let Ok(mut child) = Command::new("sh").args(["-c", &self.cmd]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
            return false;
        };
        let (Some(stdin), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return false };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in io::BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        self.proc = Some((child, stdin, rx));
        let init = self.request("initialize", json!({"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "aodd-hooks", "version": "1"}}), 30);
        if init.is_none() {
            self.stop();
            return false;
        }
        self.notify("notifications/initialized");
        true
    }

    fn stop(&mut self) {
        if let Some((mut c, _, _)) = self.proc.take() {
            let _ = c.kill();
        }
    }

    fn notify(&mut self, method: &str) {
        if let Some((_, w, _)) = self.proc.as_mut() {
            let _ = writeln!(w, "{}", json!({"jsonrpc": "2.0", "method": method})).and_then(|_| w.flush());
        }
    }

    /// One request; the result object, or None on error/timeout (the child is then stopped).
    fn request(&mut self, method: &str, params: Value, timeout_s: u64) -> Option<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let (_, w, rx) = self.proc.as_mut()?;
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if writeln!(w, "{msg}").and_then(|_| w.flush()).is_err() {
            self.stop();
            return None;
        }
        loop {
            let Ok(line) = rx.recv_timeout(Duration::from_secs(timeout_s)) else {
                self.stop();
                return None;
            };
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v.get("id").and_then(Value::as_i64) == Some(id) {
                return v.get("result").cloned();
            }
        }
    }

    pub fn tools(&mut self) -> Vec<Value> {
        if !self.start() {
            return Vec::new();
        }
        let list = self.request("tools/list", json!({}), 30);
        list.and_then(|r| r.get("tools").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.get("name").and_then(Value::as_str).is_some_and(|n| !OWN.contains(&n)))
            .collect()
    }

    pub fn call(&mut self, params: Value) -> Value {
        let unavailable = || json!({"content": [{"type": "text", "text": "error: fallback memory server unavailable"}], "isError": true});
        if !self.start() {
            return unavailable();
        }
        self.request("tools/call", params, 300).unwrap_or_else(unavailable)
    }
}

fn tools() -> Value {
    let s = |d: &str| json!({"type": "string", "description": d});
    let proj = s("vault folder name instead of cwd, e.g. general");
    let cwd = s("absolute path of the project you work in");
    json!([
        {"name": "memory_context", "description": "Project memory overview for the project at `cwd` (absolute path): where its notes live and its INDEX. Personal projects only; Company/unknown paths are refused.",
         "inputSchema": {"type": "object", "properties": {"cwd": cwd, "project": proj}, "required": []}},
        {"name": "memory_read", "description": "Read one note of the project, e.g. path='knowledge/auth-flow.md' or 'INDEX.md'.",
         "inputSchema": {"type": "object", "properties": {"cwd": {"type": "string"}, "project": proj, "path": {"type": "string"}}, "required": ["path"]}},
        {"name": "memory_find", "description": "Search notes for text. scope='project' (default; needs cwd or project) or scope='all' = the whole vault. mode='hybrid' (default), 'keyword' or 'semantic'. Returns path:line hits.",
         "inputSchema": {"type": "object", "properties": {"cwd": {"type": "string"}, "project": proj, "query": {"type": "string"}, "limit": {"type": "integer"},
            "scope": {"type": "string", "enum": ["project", "all"]}, "mode": {"type": "string", "enum": ["hybrid", "keyword", "semantic"]}}, "required": ["query"]}},
        {"name": "memory_neighbors", "description": "Traverse the vault's [[wikilink]] and markdown link graph (1-2 hops) from a wiki slug or vault-relative note path. Returns title, updated, outgoing, incoming, and optional hop2 neighbors.",
         "inputSchema": {"type": "object", "properties": {"target": s("wiki slug or vault-relative path"), "depth": s("1 (default) or 2"),
            "direction": {"type": "string", "enum": ["both", "out", "in"]}, "limit": {"type": "integer"}}, "required": ["target"]}},
        {"name": "memory_list", "description": "Browse the vault: no args = every folder with note counts; project=<name> (or cwd) = that folder's notes with titles.",
         "inputSchema": {"type": "object", "properties": {"cwd": {"type": "string"}, "project": proj}, "required": []}},
        {"name": "memory_write", "description": "Record ONE distilled item in the project's topic note knowledge/<topic>.md (created if missing; INDEX rebuilt). Same item twice is a no-op; a new status/evidence updates it. Never paste chat text, prompts or secrets: write the decision, fact, issue, fix or open item itself.",
         "inputSchema": {"type": "object", "properties": {"cwd": s("absolute path of the project"), "project": proj,
            "topic": s("slug, e.g. auth-flow; reuse an existing topic when it fits"), "kind": {"type": "string", "enum": notes::KINDS},
            "text": s("one line, at most 1200 chars"), "source_ai": s("the AI writing this, e.g. claude or agy (provenance)"),
            "status": {"type": "string", "enum": notes::STATUSES}, "evidence": s("file:line, command + result, commit hash"),
            "title": s("note title, used when the note is created")}, "required": ["topic", "kind", "text", "source_ai"]}},
        {"name": "wiki_queue", "description": "Ingest to-do: source-library items no wiki page cites yet, plus pending inbox captures.",
         "inputSchema": {"type": "object", "properties": {}, "required": []}},
        {"name": "wiki_read", "description": "Read one wiki page (front matter + body) by slug; wiki/index.md lists them.",
         "inputSchema": {"type": "object", "properties": {"slug": {"type": "string"}}, "required": ["slug"]}},
        {"name": "wiki_write", "description": "Create or replace one wiki page (whole body, markdown with [[slug]] links). Cite sources as 'vlib:<id>@mm:ss' or URLs, code as '<project>:<symbol>'. Appends wiki/log.md, rebuilds index.md. No chat text or secrets.",
         "inputSchema": {"type": "object", "properties": {"slug": s("e.g. rust-port-notes"), "title": {"type": "string"}, "body": {"type": "string"},
            "sources": {"type": "array", "items": {"type": "string"}}, "code": {"type": "array", "items": {"type": "string"}},
            "projects": {"type": "array", "items": {"type": "string"}}, "kind": {"type": "string", "enum": wiki::KINDS, "description": "answer = a saved query answer"},
            "source_ai": {"type": "string"}}, "required": ["slug", "title", "body", "source_ai"]}},
        {"name": "wiki_query", "description": "Search the wiki (pages ranked, title weighs double), knowledge notes and the source library (hits with timestamp citations). Answer from these with citations; save a worthwhile answer with wiki_write kind=answer.",
         "inputSchema": {"type": "object", "properties": {"q": {"type": "string"}, "limit": {"type": "integer"}, "vlib": {"type": "boolean"}}, "required": ["q"]}},
        {"name": "wiki_lint", "description": "Wiki health report (JSON): orphans, broken_links, missing_sources, uningested, stale (> stale_days), dead_code_refs, contradiction_candidates for you to judge.",
         "inputSchema": {"type": "object", "properties": {"stale_days": {"type": "integer"}}, "required": []}},
        {"name": "search", "description": "Search past memory: notes plus every past session's turns and tool calls. Returns a compact index with #ids. Start here.",
         "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}, "cwd": {"type": "string"}}, "required": ["query"]}},
        {"name": "timeline", "description": "Show what happened around one #id in its session.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer"}, "before": {"type": "integer"}, "after": {"type": "integer"}}, "required": ["id"]}},
        {"name": "get_observations", "description": "Full text of chosen #ids (batch them).",
         "inputSchema": {"type": "object", "properties": {"ids": {"type": "array", "items": {"type": "integer"}}}, "required": ["ids"]}},
        {"name": "project_search", "description": "One call over a project's code AND its memory notes; mode callers (or a 'who calls X' query) lists callers/impact. Compact JSON: total counts, path/line/symbol hits (<=200 char snippets), 'warning' if the code index lags HEAD. mode all = memory + code + knowledge wiki + source library. mode auto picks by query shape. Narrow the query when total > shown. snippets=N adds source for the top N graph hits; mode overview = architecture summary (no query); mode changed = blast radius of the branch diff (query = optional base ref). Replies stay under ~2.5 KB.",
         "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "cwd": s("absolute project path"), "project": s("vault folder name instead of cwd"),
            "mode": {"type": "string", "enum": ["auto", "memory", "code", "both", "all", "callers", "overview", "changed"]},
            "limit": {"type": "integer", "description": "max hits, default 8, cap 20"},
            "snippets": {"type": "integer", "description": "attach source (6 lines) to the top N graph hits, cap 5"}}, "required": []}}
    ])
}

pub fn handle_with_allowlist(
    msg: &Map<String, Value>,
    fb: &mut Option<Fallback>,
    allowlist: Option<&[String]>,
) -> Option<Value> {
    let full = Value::Object(msg.clone());
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let res = match method {
        "initialize" => {
            let pv = full.pointer("/params/protocolVersion").cloned().unwrap_or_else(|| json!("2024-11-05"));
            json!({"protocolVersion": pv, "capabilities": {"tools": {}}, "serverInfo": {"name": "memory", "version": "1.0"}})
        }
        "tools/list" => {
            let mut all = tools().as_array().cloned().unwrap_or_default();
            if let Some(allowed) = allowlist {
                all.retain(|t| {
                    t.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| allowed.iter().any(|a| a == n))
                });
            }
            if let Some(f) = fb.as_mut() {
                all.extend(f.tools());
            }
            json!({"tools": all})
        }
        "tools/call" => {
            let name = full.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            if let (false, Some(f)) = (OWN.contains(&name), fb.as_mut()) {
                let params = full.get("params").cloned().unwrap_or_default();
                return Some(json!({"jsonrpc": "2.0", "id": id, "result": f.call(params)}));
            }
            let args = full.pointer("/params/arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            let (text, err) = match notes::call(name, &args) {
                Ok(t) => (t, false),
                Err(e) => (format!("error: {e}"), true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": err})
        }
        "ping" => json!({}),
        _ => {
            if id.is_null() {
                return None;
            }
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": res}))
}

pub(crate) fn parse_mcp_flags(rest: &[String]) -> Result<(Option<String>, Option<Vec<String>>), String> {
    let mut fallback: Option<String> = None;
    let mut profile_flag: Option<String> = None;
    let mut tools_flag: Option<String> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--fallback" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(USAGE.to_string());
                };
                fallback = Some(val.clone());
                i += 2;
            }
            "--profile" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(USAGE.to_string());
                };
                profile_flag = Some(val.clone());
                i += 2;
            }
            "--tools" => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(USAGE.to_string());
                };
                tools_flag = Some(val.clone());
                i += 2;
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    let profile = profile_flag
        .or_else(|| std::env::var("AODD_MCP_PROFILE").ok())
        .unwrap_or_else(|| "full".to_string());
    let mut allowlist = profile_tools(&profile)?;
    let tools_env = std::env::var("AODD_MCP_TOOLS").ok();
    if let Some(csv) = tools_flag.or(tools_env).filter(|s| !s.trim().is_empty()) {
        allowlist = Some(parse_tools_csv(&csv));
    }
    Ok((fallback, allowlist))
}

pub fn run(args: &[String]) -> i32 {
    let rest = match notes::apply_flags(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("memory mcp: {e}");
            return 1;
        }
    };
    let (fb_cmd, allowlist) = match parse_mcp_flags(&rest) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let mut fb = fb_cmd.map(Fallback::new);
    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Object(m)) => handle_with_allowlist(&m, &mut fb, allowlist.as_deref()),
            _ => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}})),
        };
        if let Some(r) = reply {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
    if let Some(f) = fb.as_mut() {
        f.stop();
    }
    0
}
