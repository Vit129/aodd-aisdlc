//! Port of `scripts/check_agy_proposal.py`: `aodd-hooks check-agy-proposal <proposal.md>...`.
//! Rejects an agy proposal that lacks its evidence chain. Exit 1 on any reject.
use fancy_regex::Regex;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

const FIELDS: [&str; 11] = [
    "Project", "Repo", "What", "Analysis", "Code", "Test", "Fix", "Verified", "Prevention", "Commit",
    "Proposed change",
];
const MIN_LEN: usize = 8; // shorter than this is a placeholder ("TBD", "n/a", "yes")

static FIELD_RE: LazyLock<Regex> = LazyLock::new(|| {
    let names = FIELDS.iter().map(|f| fancy_regex::escape(f).into_owned()).collect::<Vec<_>>();
    Regex::new(&format!(r"(?m)^\s*-\s*\*\*({}):\*\*", names.join("|"))).unwrap()
});
static HASH_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[0-9a-f]{7,40}\b").unwrap());

/// {field: value}; a value runs until the next known field (so code blocks may span lines).
fn fields(text: &str) -> HashMap<String, String> {
    let marks: Vec<(String, usize, usize)> = FIELD_RE
        .captures_iter(text)
        .filter_map(|c| c.ok())
        .map(|c| {
            let whole = c.get(0).unwrap();
            (c.get(1).unwrap().as_str().to_string(), whole.start(), whole.end())
        })
        .collect();
    let mut out = HashMap::new();
    for (i, (name, _, end)) in marks.iter().enumerate() {
        let stop = marks.get(i + 1).map_or(text.len(), |next| next.1);
        out.insert(name.clone(), text[*end..stop].trim().to_string());
    }
    out
}

fn commit_exists(repo: &Path, hash: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "-e", &format!("{hash}^{{commit}}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Python: Path(value.strip("` ").replace("~", home, 1)); an empty value is "." (the cwd).
fn repo_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim_matches(|c| c == '`' || c == ' ');
    let home = std::env::var("HOME").unwrap_or_default();
    let expanded = trimmed.replacen('~', &home, 1);
    if expanded.is_empty() { PathBuf::from(".") } else { PathBuf::from(expanded) }
}

pub fn problems(text: &str) -> Vec<String> {
    let f = fields(text);
    let get = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
    let mut out = Vec::new();
    for k in FIELDS {
        if !matches!(k, "Project" | "Repo" | "Commit") && get(k).chars().count() < MIN_LEN {
            out.push(format!("missing or empty **{k}:**"));
        }
    }
    for k in ["Project", "Repo", "Commit"] {
        if get(k).is_empty() {
            out.push(format!("missing **{k}:**"));
        }
    }
    let what = get("What");
    if !what.is_empty() && !what.contains(".claude/") {
        out.push("What does not target ~/.claude: a project lesson goes in that project's AGENTS.md on its branch".into());
    }
    let repo = repo_path(get("Repo"));
    let hashes: Vec<&str> = HASH_RE.find_iter(get("Commit")).filter_map(|m| m.ok()).map(|m| m.as_str()).collect();
    if !get("Repo").is_empty() && !repo.join(".git").exists() {
        out.push(format!("Repo is not a git repo: {}", repo.display()));
    } else if !get("Commit").is_empty() && hashes.is_empty() {
        out.push("Commit has no commit hash".into());
    } else if !hashes.is_empty() && !hashes.iter().any(|h| commit_exists(&repo, h)) {
        out.push(format!("Commit {} does not exist in {}", hashes[0], repo.display()));
    }
    if !get("Test").is_empty() && get("Test") == get("Verified") {
        out.push("Verified repeats Test: show the re-run after the fix".into());
    }
    out
}

/// Prints `<path>: ok` or `<path>: REJECT: ...` per file; returns 1 if any file is rejected.
pub fn check(paths: &[String], out: &mut impl Write) -> i32 {
    let mut bad = 0;
    for path in paths {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{path}: {e}");
                return 1;
            }
        };
        // Python read_text(errors="ignore"): invalid UTF-8 bytes are dropped, not replaced.
        let text: String = bytes.utf8_chunks().map(|c| c.valid()).collect();
        let found = problems(&text);
        let verdict = if found.is_empty() { "ok".to_string() } else { format!("REJECT: {}", found.join("; ")) };
        let _ = writeln!(out, "{path}: {verdict}");
        if !found.is_empty() {
            bad += 1;
        }
    }
    if bad > 0 { 1 } else { 0 }
}

pub fn run(args: &[String]) -> i32 {
    check(args, &mut std::io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A temp git repo with one commit; returns (repo, short sha).
    fn make_repo(tag: &str) -> (PathBuf, String) {
        let repo = std::env::temp_dir().join(format!("aodd-agy-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&repo);
        fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| Command::new("git").arg("-C").arg(&repo).args(args).output().unwrap();
        git(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("f"), "1").unwrap();
        git(&["add", "."]);
        let commit = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args([
                "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null",
                "commit", "-qm", "fix",
            ])
            .output()
            .unwrap();
        assert!(commit.status.success());
        let sha = String::from_utf8(git(&["rev-parse", "--short", "HEAD"]).stdout).unwrap().trim().to_string();
        (repo, sha)
    }

    fn good_text(repo: &Path, sha: &str) -> String {
        format!(
            "# agy-proposal: x\n\
- **Project:** demo\n\
- **Repo:** {}\n\
- **What:** ~/.claude/skills/git-safety/SKILL.md\n\
- **Analysis:** root cause is X; recurs whenever Y; belongs in ~/.claude because every repo does Y\n\
- **Code:** scripts/x.py:12\n\
- **Test:** `python3 t.py` -> AssertionError line 4\n\
- **Fix:** set GIT_CONFIG_GLOBAL in the test env\n\
- **Verified:** `python3 t.py` -> ok (exit 0)\n\
- **Prevention:** a guard test in t.py that fails on the old pattern\n\
- **Commit:** {}\n\
- **Proposed change:**\n  ```diff\n  + a new pitfall line\n  ```\n",
            repo.display(),
            sha
        )
    }

    #[test]
    fn agy_proposal_rules() {
        let (repo, sha) = make_repo("rules");
        let repo_s = repo.display().to_string();
        let good = good_text(&repo, &sha);
        assert_eq!(problems(&good), Vec::<String>::new());

        let no_analysis = good.replace("- **Analysis:** root cause is X; recurs whenever Y; belongs in ~/.claude because every repo does Y\n", "");
        assert!(problems(&no_analysis).iter().any(|p| p.contains("Analysis")));
        // the commit hash must exist
        assert!(problems(&good.replace(&sha, "deadbee")).iter().any(|p| p.contains("Commit")));
        assert!(problems(&good.replace(&format!("- **Commit:** {sha}"), "- **Commit:** pushed it")).iter().any(|p| p.contains("hash")));
        // Prevention is required
        let no_prevention = good.replace("- **Prevention:** a guard test in t.py that fails on the old pattern\n", "");
        assert!(problems(&no_prevention).iter().any(|p| p.contains("Prevention")));
        assert!(problems(&good.replace("~/.claude/skills/git-safety/SKILL.md", "src/app.js")).iter().any(|p| p.contains("AGENTS.md")));
        assert!(problems(&good.replace(&repo_s, "/nonexistent")).iter().any(|p| p.contains("not a git repo")));
        let same = good.replace("`python3 t.py` -> ok (exit 0)", "`python3 t.py` -> AssertionError line 4");
        assert!(problems(&same).iter().any(|p| p.contains("repeats")));
        // placeholder Test value
        assert!(problems(&good.replace("`python3 t.py` -> AssertionError line 4", "n/a")).iter().any(|p| p.contains("Test")));

        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn agy_proposal_check_exit_codes() {
        assert_eq!(check(&[], &mut Vec::new()), 0);
        let dir = std::env::temp_dir().join(format!("aodd-agy-cli-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.md");
        fs::write(&bad, "- **Project:** demo\n").unwrap();
        let mut buf = Vec::new();
        assert_eq!(check(&[bad.display().to_string()], &mut buf), 1);
        let line = String::from_utf8(buf).unwrap();
        assert!(line.contains(": REJECT: "), "{line}");
        let _ = fs::remove_dir_all(&dir);
    }
}
