//! Vault link graph on the command line: `aodd-hooks memory graph <vault>` and `aodd-hooks memory backlinks <vault> [--apply]`.
//!
//! `graph` prints `{"nodes": {path: {title, updated}}, "outgoing": {path: [path]}, "incoming": {path: [path]}}` for
//! wiki pages, knowledge and plans notes (the graph `memory_neighbors` walks). `backlinks` writes the auto
//! `## Linked from` block at the end of every wiki page and knowledge note that others link to, and removes it
//! where nothing links any more; it prints the vault-relative paths it changed (or would change, without --apply).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{json, Map, Value};

use super::notes::{self, normpath, py_strip, split_frontmatter, Scope};
use super::read_lossy;

static BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\n*<!-- auto:backlinks -->.*?<!-- /auto:backlinks -->\n*").unwrap());
static TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^title:[ \t]*(.*)$").unwrap());

pub fn run_graph(args: &[String]) -> i32 {
    let Some(v) = args.first() else {
        eprintln!("usage: aodd-hooks memory graph <vault dir>");
        return 2;
    };
    let g = notes::scan_graph_in(Path::new(v), Scope::Full);
    let nodes: Map<String, Value> =
        g.nodes.iter().map(|(k, n)| (k.clone(), json!({"title": n.title, "updated": n.updated}))).collect();
    let sorted = |m: &HashMap<String, Vec<String>>| -> BTreeMap<String, Vec<String>> { m.clone().into_iter().collect() };
    println!("{}", json!({"nodes": nodes, "outgoing": sorted(&g.outgoing), "incoming": sorted(&g.incoming)}));
    0
}

/// knowledge_graph.title_of: a `title:` front-matter string, else the first `# ` heading, else the file stem.
fn title_of(rel: &str, text: &str) -> String {
    let (head, body) = match text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")) {
        Some((h, b)) => (h.to_string(), b.to_string()),
        None => (String::new(), text.to_string()),
    };
    let fm = TITLE_RE.captures(&head).ok().flatten().and_then(|c| c.get(1)).map(|m| py_strip(m.as_str()).to_string());
    let fm = fm.and_then(|v| match serde_json::from_str::<Value>(&v) {
        Ok(Value::String(s)) => Some(s),
        Ok(_) => None,
        Err(_) => Some(v),
    });
    fm.filter(|t| !t.is_empty())
        .or_else(|| body.lines().find(|l| l.starts_with("# ")).map(|l| py_strip(&l[2..]).to_string()))
        .unwrap_or_else(|| {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        })
}

/// os.path.relpath between two vault-relative paths: `to` as seen from the folder `from_dir`.
fn relpath(to: &str, from_dir: &str) -> String {
    let t: Vec<&str> = to.split('/').collect();
    let f: Vec<&str> = from_dir.split('/').filter(|p| !p.is_empty()).collect();
    let common = t.iter().zip(&f).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; f.len().saturating_sub(common)];
    out.extend(&t[common..]);
    out.join("/")
}

/// Inbound links per node, resolved like knowledge_graph.resolve: the first existing file among the candidates
/// wins (even when it is not a node), then a unique file name, preferring the source's own project.
fn inbound(root: &Path, files: &[String], texts: &HashMap<String, String>) -> HashMap<String, BTreeSet<String>> {
    let nodes: BTreeSet<&String> = files.iter().collect();
    let mut by_stem: HashMap<&str, Vec<&String>> = HashMap::new();
    for f in files {
        let name = f.rsplit('/').next().unwrap_or(f);
        by_stem.entry(name.strip_suffix(".md").unwrap_or(name)).or_default().push(f);
    }
    let exists = |rel: &str| -> Option<String> {
        let n = normpath(rel);
        (!n.starts_with("..") && n != "." && root.join(&n).is_file()).then_some(n)
    };
    let mut inc: HashMap<String, BTreeSet<String>> = files.iter().map(|f| (f.clone(), BTreeSet::new())).collect();
    for src in files {
        let proj = src.split('/').next().unwrap_or("");
        let dir = src.rsplit_once('/').map_or("", |x| x.0);
        let (_, body) = split_frontmatter(&texts[src]);
        let (wiki, md) = notes::link_targets(&body);
        let mut hit = |dest: Option<String>| {
            if let Some(d) = dest.filter(|d| d != src && nodes.contains(d)) {
                inc.get_mut(&d).unwrap().insert(src.clone());
            }
        };
        for t in &md {
            hit(exists(&format!("{dir}/{t}")));
        }
        for t in &wiki {
            let tt = if t.ends_with(".md") { t.clone() } else { format!("{t}.md") };
            let found = [format!("wiki/pages/{tt}"), tt.clone(), format!("{proj}/{tt}")].iter().find_map(|c| exists(c));
            let found = found.or_else(|| {
                if t.contains('/') {
                    return None;
                }
                let name = t.rsplit('/').next().unwrap_or(t);
                let stem = match name.rfind('.') {
                    Some(i) if i > 0 => &name[..i],
                    _ => name,
                };
                let all = by_stem.get(stem).cloned().unwrap_or_default();
                let same: Vec<&String> = all.iter().copied().filter(|c| c.split('/').next() == Some(proj)).collect();
                let pool = if same.is_empty() { all } else { same };
                (pool.len() == 1).then(|| pool[0].clone())
            });
            hit(found);
        }
    }
    inc
}

pub fn run_backlinks(args: &[String]) -> i32 {
    let apply = args.iter().any(|a| a == "--apply");
    let Some(v) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: aodd-hooks memory backlinks <vault dir> [--apply]");
        return 2;
    };
    let root: PathBuf = super::resolve(Path::new(v));
    let files: Vec<String> = notes::scan_graph_in(&root, Scope::Knowledge).order;
    let texts: HashMap<String, String> =
        files.iter().map(|f| (f.clone(), read_lossy(&root.join(f)).unwrap_or_default())).collect();
    let titles: HashMap<&String, String> = files.iter().map(|f| (f, title_of(f, &texts[f]))).collect();
    let inc = inbound(&root, &files, &texts);
    let mut changed = 0;
    for f in &files {
        let dir = f.rsplit_once('/').map_or("", |x| x.0);
        let block = (!inc[f].is_empty()).then(|| {
            let rows: Vec<String> =
                inc[f].iter().map(|s| format!("- [{}]({})", titles[s], relpath(s, dir))).collect();
            format!("<!-- auto:backlinks -->\n## Linked from\n\n{}\n<!-- /auto:backlinks -->", rows.join("\n"))
        });
        let text = &texts[f];
        let base = BLOCK_RE.replace_all(text, "\n");
        let new = format!("{}\n{}", base.trim_end(), block.map_or(String::new(), |b| format!("\n{b}\n")));
        if &new != text {
            changed += 1;
            println!("{f}");
            if apply {
                if let Err(e) = notes::atomic_write(&root.join(f), &new) {
                    eprintln!("{f}: {e}");
                    return 1;
                }
            }
        }
    }
    eprintln!("{changed} file(s) {}", if apply { "changed" } else { "would change (dry run)" });
    0
}

#[cfg(test)]
mod tests {
    use super::relpath;

    #[test]
    fn relpath_handles_root_sibling_and_parent_dirs() {
        assert_eq!(relpath("proj/knowledge/a.md", "proj/knowledge"), "a.md");
        assert_eq!(relpath("proj/knowledge/a.md", "wiki/pages"), "../../proj/knowledge/a.md");
        assert_eq!(relpath("proj/INDEX.md", "proj/knowledge/sub"), "../../INDEX.md");
        assert_eq!(relpath("INDEX.md", ""), "INDEX.md");
        assert_eq!(relpath("a.md", "/"), "a.md");
        assert_eq!(relpath("a", "a/b"), "..");
    }
}
