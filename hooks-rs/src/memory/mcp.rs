//! `aodd-hooks memory mcp [--vault DIR] [--personal DIR] [--company DIRS]`: the `memory` MCP server (stdio,
//! newline-delimited JSON-RPC) for the shared project notes. Any MCP client (Claude Code, Codex, agy) points at
//! this command; the vault comes from `--vault` or `AODD_VAULT_REPO`.

use std::io::{self, BufRead, Write};

use serde_json::{json, Map, Value};

use super::notes;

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
            "title": s("note title, used when the note is created")}, "required": ["topic", "kind", "text", "source_ai"]}}
    ])
}

pub fn handle(msg: &Map<String, Value>) -> Option<Value> {
    let full = Value::Object(msg.clone());
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let res = match method {
        "initialize" => {
            let pv = full.pointer("/params/protocolVersion").cloned().unwrap_or_else(|| json!("2024-11-05"));
            json!({"protocolVersion": pv, "capabilities": {"tools": {}}, "serverInfo": {"name": "memory", "version": "1.0"}})
        }
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = full.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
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

pub fn run(args: &[String]) -> i32 {
    if let Err(e) = notes::apply_flags(args) {
        eprintln!("memory mcp: {e}");
        return 1;
    }
    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Object(m)) => handle(&m),
            _ => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}})),
        };
        if let Some(r) = reply {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
    0
}
