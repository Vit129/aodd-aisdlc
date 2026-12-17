//! Central project-memory vault layout (port of scripts/lib/memory_root.py + project_memory.target/context).
//!
//!   <personal>/<proj>            -> <vault>/memory-vault/<proj>
//!   ~/.claude, ~/.agents         -> <vault>/memory-vault/claude-workspace
//!   ~/.codex / ~/.gemini         -> codex-workspace / antigravity-workspace
//!   Company and unknown paths    -> never the vault
//!
//! Opt-in by config: nothing is set by default. The hooks are inert unless `AODD_VAULT_REPO` is set and that
//! directory exists. `AODD_PERSONAL_ROOT` (the folder holding your Personal projects) enables the per-project
//! mapping; without it only tool workspaces map. `AODD_VAULT_REMOTE` is used only for the clone hint.
//! `AODD_COMPANY_ROOTS` (path list) names Company folders that are never read or written centrally.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::resolve;
use crate::paths::{expand_env_path, user_home};

pub const VAULT_ROOT_NAME: &str = "memory-vault";
const CURATED: [&str; 6] = ["PLAYBOOK.md", "SKILL-LOG.md", "INDEX.md", "SESSION-TOPICS.md", "knowledge", "plans"];
const MAX_CONTEXT: usize = 6000;

fn env_path(key: &str) -> Option<PathBuf> {
    env::var(key).ok().filter(|v| !v.is_empty()).map(|v| expand_env_path(&v))
}

/// The folder that holds Personal projects. None unless `AODD_PERSONAL_ROOT` is set.
pub fn personal() -> Option<PathBuf> {
    env_path("AODD_PERSONAL_ROOT")
}

/// The vault repo checkout. None unless `AODD_VAULT_REPO` is set.
pub fn repo() -> Option<PathBuf> {
    env_path("AODD_VAULT_REPO")
}

pub fn central() -> Option<PathBuf> {
    repo().map(|r| r.join(VAULT_ROOT_NAME))
}

/// True only when `AODD_VAULT_REPO` is set and that directory exists.
pub fn enabled() -> bool {
    repo().is_some_and(|r| r.is_dir())
}

pub fn clone_hint() -> String {
    let remote = env::var("AODD_VAULT_REMOTE").unwrap_or_else(|_| "<vault remote url>".into());
    let dir = repo().map_or_else(|| "<AODD_VAULT_REPO>".to_string(), |r| r.display().to_string());
    format!("git clone \"{remote}\" \"{dir}\"")
}

/// The agent tool homes and the vault workspace each one maps to.
fn workspace_homes() -> [(PathBuf, &'static str); 4] {
    let h = user_home();
    [
        (resolve(&h.join(".claude")), "claude-workspace"),
        (resolve(&h.join(".agents")), "claude-workspace"),
        (resolve(&h.join(".codex")), "codex-workspace"),
        (resolve(&h.join(".gemini")), "antigravity-workspace"),
    ]
}

/// Machine-local agent-memory dirs whose curated items live in the vault now.
fn local_dirs() -> Vec<PathBuf> {
    [".claude", ".codex", ".gemini", ".agents"].iter().map(|d| user_home().join(d).join("agent-memory")).collect()
}

/// Company folders from `AODD_COMPANY_ROOTS` only. Empty when unset: nothing is treated as Company by default.
fn company_roots() -> Vec<PathBuf> {
    match env::var_os("AODD_COMPANY_ROOTS").filter(|v| !v.is_empty()) {
        Some(raw) => env::split_paths(&raw).map(|p| expand_env_path(&p.to_string_lossy())).collect(),
        None => Vec::new(),
    }
}

/// The vault repo's own folder name, when a vault is configured.
fn repo_name() -> Option<String> {
    repo().map(|r| name_of(&r))
}

fn abs(p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { env::current_dir().unwrap_or_default().join(p) }
}

/// Lexical normalisation (Python `os.path.abspath`): no symlink resolution, `.`/`..` folded.
pub fn abspath(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in abs(p).components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn checkout_root(path: &Path) -> PathBuf {
    let p = resolve(&abs(path));
    p.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf).unwrap_or(p)
}

/// A linked worktree's `.git` file points back to the main repo; every worktree shares its memory.
fn main_worktree(d: &Path) -> PathBuf {
    let Ok(text) = fs::read_to_string(d.join(".git")) else { return d.to_path_buf() };
    let Some(gd) = text.trim().strip_prefix("gitdir:") else { return d.to_path_buf() };
    let gd = resolve(&d.join(gd.trim()));
    let Ok(common) = fs::read_to_string(gd.join("commondir")) else { return d.to_path_buf() };
    let common = resolve(&gd.join(common.trim()));
    match common.parent() {
        Some(p) if common.file_name().is_some_and(|n| n == ".git") && common.is_dir() => p.to_path_buf(),
        _ => d.to_path_buf(),
    }
}

pub fn project_root(path: &Path) -> PathBuf {
    let d = checkout_root(path);
    if d.join(".git").is_file() { main_worktree(&d) } else { d }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// (kind, name): personal/<proj>, workspace/<ws>, company/<repo>, central, unknown.
pub fn classify(path: &Path) -> (&'static str, Option<String>) {
    let root = project_root(path);
    if let Some((_, ws)) = workspace_homes().iter().find(|(h, _)| *h == root) {
        return ("workspace", Some((*ws).to_string()));
    }
    // A tool home that is a symlink into a larger checkout (e.g. ~/.claude -> <vault>/<config dir>): the checkout
    // root is above the home, so match the path itself against the home instead.
    let real = resolve(&abs(path));
    if let Some((_, ws)) = workspace_homes().iter().find(|(h, _)| real.starts_with(h) && h.starts_with(&root) && *h != root) {
        return ("workspace", Some((*ws).to_string()));
    }
    if let Some(pers) = personal() {
        if root.parent() == Some(resolve(&pers).as_path()) {
            return if repo_name().as_deref() == Some(name_of(&root).as_str()) {
                ("central", None)
            } else {
                ("personal", Some(name_of(&root)))
            };
        }
    }
    for c in company_roots() {
        let c = resolve(&c);
        let hidden = name_of(&c).starts_with('.');
        if root == c || (root.starts_with(&c) && hidden) {
            return ("company", Some(name_of(&c)));
        }
        if let Ok(rel) = root.strip_prefix(&c) {
            return ("company", rel.components().next().map(|x| x.as_os_str().to_string_lossy().into_owned()));
        }
    }
    ("unknown", None)
}

/// `<Personal>/<proj>/agent-memory/...` (the retired per-repo location) -> (proj, path under agent-memory).
pub fn personal_project_of(file: &Path) -> Option<(String, PathBuf)> {
    let rel = abspath(file).strip_prefix(abspath(&personal()?)).ok()?.to_path_buf();
    let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if parts.len() >= 3 && parts[1] == "agent-memory" && repo_name().as_deref() != Some(parts[0].as_str()) {
        let inner: PathBuf = parts[2..].iter().collect();
        return Some((parts[0].clone(), inner));
    }
    None
}

/// A curated item (PLAYBOOK, knowledge/, plans/ ...) under a tool's local agent-memory dir.
pub fn curated_local_rel(file: &Path) -> Option<PathBuf> {
    let real = resolve(&abs(file));
    local_dirs().iter().find_map(|ld| {
        let rel = real.strip_prefix(resolve(ld)).ok()?;
        let first = rel.components().next()?.as_os_str().to_string_lossy().into_owned();
        CURATED.contains(&first.as_str()).then(|| rel.to_path_buf())
    })
}

pub fn workspace_of(file: &Path) -> &'static str {
    let real = resolve(&abs(file));
    workspace_homes().iter().find(|(h, _)| real.starts_with(h)).map_or("claude-workspace", |(_, n)| n)
}

/// (name, central dir) for a Personal project or tool workspace; Company/unknown/central are refused.
pub fn target(cwd: &str) -> Result<(String, PathBuf), String> {
    let p = expand_env_path(cwd);
    if cwd.is_empty() || !p.is_absolute() {
        return Err("cwd must be the absolute path of the project you are working in".into());
    }
    let name = match classify(&p) {
        ("company", _) => return Err("Company project: its memory stays inside the Company repo; nothing is read or written centrally".into()),
        ("central", _) => return Err("this is the memory repo itself; pass project=<vault folder> instead of cwd".into()),
        ("personal" | "workspace", Some(n)) => n,
        _ => return Err("not a Personal project (AODD_PERSONAL_ROOT/<project>) or tool workspace; central memory is not used here".into()),
    };
    if !enabled() {
        return Err(format!("central memory repo is not configured or not cloned (set AODD_VAULT_REPO): {}", clone_hint()));
    }
    let central = central().ok_or("central memory repo is not configured (set AODD_VAULT_REPO)")?;
    let d = central.join(&name);
    if resolve(&d).parent() != Some(resolve(&central).as_path()) {
        return Err("project memory dir resolves outside the central repo".into());
    }
    Ok((name, d))
}

const TOOL_HINT: &str = "Shared project memory (same notes for Claude, Codex and agy): use the `memory` MCP tools if available (`memory_list`, `memory_find`, `memory_read`, `memory_write`), otherwise read and write distilled notes directly as markdown under $AODD_VAULT_REPO/memory-vault/<project>/knowledge/<topic>.md (one distilled decision, fact, issue, fix or open item with status and evidence). Never store chat text or prompts.";

/// Startup context: where the memory is, the project's INDEX and how to read/write it.
pub fn context(cwd: &str) -> Result<String, String> {
    let (name, d) = target(cwd)?;
    let head = format!("# Project memory: {name}\nDir: {}\n{TOOL_HINT}\n", d.display());
    let idx = d.join("INDEX.md");
    let Some(body) = super::read_lossy(&idx).filter(|_| idx.is_file()) else {
        return Ok(format!("{head}\n(no notes yet for this project)"));
    };
    let body = if super::clen(&body) > MAX_CONTEXT {
        format!("{}\n… (INDEX truncated; use memory_read with path INDEX.md)", super::clip(&body, MAX_CONTEXT))
    } else {
        body
    };
    Ok(format!("{head}\n{body}"))
}

/// `aodd-hooks memory resolve [--vault DIR] [--personal DIR] [--company DIR[:DIR...]] <path>`: where the project
/// memory for `<path>` lives, as JSON `{"kind", "name", "project_root", "memory_dir", "error"}`. The flags override
/// `AODD_VAULT_REPO`, `AODD_PERSONAL_ROOT` and `AODD_COMPANY_ROOTS` for this call, so a caller outside this package
/// can point it at any vault. Exit 0 when `memory_dir` is set, 3 when the path has no central memory (Company,
/// unknown, the vault itself, or no vault configured), 1 on bad arguments.
pub fn cli_resolve(args: &[String]) -> i32 {
    let mut path: Option<&str> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let key = match a.as_str() {
            "--vault" => "AODD_VAULT_REPO",
            "--personal" => "AODD_PERSONAL_ROOT",
            "--company" => "AODD_COMPANY_ROOTS",
            p if !p.starts_with("--") && path.is_none() => {
                path = Some(p);
                continue;
            }
            other => {
                eprintln!("memory resolve: unexpected argument '{other}'");
                return 1;
            }
        };
        let Some(v) = it.next() else {
            eprintln!("memory resolve: {a} needs a value");
            return 1;
        };
        // SAFETY: single-threaded CLI; set before any other code reads the environment.
        unsafe { env::set_var(key, v) };
    }
    let Some(path) = path else {
        eprintln!("usage: aodd-hooks memory resolve [--vault DIR] [--personal DIR] [--company DIRS] <path>");
        return 1;
    };
    let p = expand_env_path(path);
    let (kind, name) = classify(&p);
    let (memory_dir, error) = match target(&abspath(&p).to_string_lossy()) {
        Ok((_, d)) => (Some(d.to_string_lossy().into_owned()), None),
        Err(e) => (None, Some(e)),
    };
    let ok = memory_dir.is_some();
    let out = serde_json::json!({
        "kind": kind,
        "name": name,
        "project_root": project_root(&p).to_string_lossy(),
        "memory_dir": memory_dir,
        "error": error,
    });
    println!("{out}");
    if ok { 0 } else { 3 }
}
