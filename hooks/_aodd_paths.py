"""Where AODD keeps its files. Standard library only; every variable is optional.

AODD_HOME     ~/.aodd
AODD_REPORTS  $AODD_HOME/pending-reports   audit reports, agent-ops reports, agy proposals (decided ones in done/)
AODD_STATE    $AODD_HOME/state             hook state (one marker per session)
AODD_PLANS    $AODD_HOME/plans             briefs, ai-sdlc progress files, handoffs; may contain {project}
AODD_WORKLOG  $AODD_HOME/work-log          one JSONL file per week (<YYYY-MM>-<DD>-<DD>.jsonl), written by the work-log hook
AODD_MEMORY   $AODD_HOME/memory            memory module: knowledge/*.md, <project>/SESSION-TOPICS.md;
                                           an os.pathsep list is allowed: memory() = first, memory_dirs() = all
AODD_WORKSPACE  <claude home>              memory module: dirs (os.pathsep list) where the central report
                                           queue is shown at session start; default CLAUDE_HOME or ~/.claude
AODD_WORKLOG_SKIP  (empty)                 path globs (os.pathsep list) of session dirs the Work Log skips

{project} = folder name of the git repo that holds the session's working directory (the directory
itself when there is no .git above it). Shell: python3 hooks/_aodd_paths.py reports|state|plans [cwd]
"""
import os

# Claude Code does not expand $VARS in settings.json "env", so a value like "$HOME/notes" arrives literally
# and would create a folder named "$HOME" in the cwd. Expand once at import, for every reader.
for _k, _v in list(os.environ.items()):
    if _k.startswith("AODD_") or _k == "CLAUDE_HOME":
        os.environ[_k] = os.path.expanduser(os.path.expandvars(_v))
import sys
from pathlib import Path


def home() -> Path:
    return Path(os.environ.get("AODD_HOME") or Path.home() / ".aodd").expanduser()


def reports() -> Path:
    return Path(os.environ.get("AODD_REPORTS") or home() / "pending-reports").expanduser()


def state() -> Path:
    return Path(os.environ.get("AODD_STATE") or home() / "state").expanduser()


def worklog() -> Path:
    return Path(os.environ.get("AODD_WORKLOG") or home() / "work-log").expanduser()


def memory_dirs() -> list:
    """All memory roots: AODD_MEMORY may be an os.pathsep-separated list; default one root under AODD_HOME."""
    raw = os.environ.get("AODD_MEMORY")
    dirs = [d for d in raw.split(os.pathsep) if d] if raw else []
    return [Path(d).expanduser() for d in dirs] or [(home() / "memory").expanduser()]


def memory() -> Path:
    return memory_dirs()[0]  # first root: where new notes are written


def claude_home() -> Path:
    return Path(os.environ.get("CLAUDE_HOME") or Path.home() / ".claude").expanduser()


def workspace_dirs() -> list:
    raw = os.environ.get("AODD_WORKSPACE")
    dirs = [d for d in raw.split(os.pathsep) if d] if raw else [str(claude_home())]
    return [Path(d).expanduser().resolve() for d in dirs]


def _worktree_repo_root(d: Path, git_file: Path) -> Path:
    """Resolve a linked worktree's .git file back to its primary repository root; keep submodules/malformed files as d."""
    try:
        raw = git_file.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return d
    first = next((ln.strip() for ln in raw.splitlines() if ln.strip()), "")
    if not first.startswith("gitdir:"):
        return d
    raw_gd = first[len("gitdir:"):].strip()
    if not raw_gd:
        return d
    gd = (d / raw_gd).resolve()
    common_file = gd / "commondir"
    if common_file.is_file():
        try:
            common_raw = common_file.read_text(encoding="utf-8", errors="replace").strip()
        except OSError:
            common_raw = ""
        if common_raw:
            common = (gd / common_raw).resolve()
            if common.name == ".git" and common.parent.name:
                return common.parent
    if gd.parent.name == "worktrees" and gd.parent.parent.name == ".git" and gd.parent.parent.parent.name:
        return gd.parent.parent.parent
    return d


def project(cwd=None) -> str:
    start = Path(cwd or os.getcwd()).expanduser().resolve()
    for d in (start, *start.parents):
        dot_git = d / ".git"
        if dot_git.is_dir():
            return d.name
        if dot_git.is_file():
            return _worktree_repo_root(d, dot_git).name
    return start.name


def plans(cwd=None) -> Path:
    tpl = os.environ.get("AODD_PLANS") or str(home() / "plans")
    return Path(tpl.replace("{project}", project(cwd)) if "{project}" in tpl else tpl).expanduser()


def session_id(transcript) -> str:
    """Short session key for audit filenames: disambiguates Antigravity transcript.jsonl and Codex rollout-*.jsonl."""
    p = Path(transcript)
    if p.stem in ("transcript", "transcript_full"):
        for part in reversed(p.parent.parts):
            if part not in (".system_generated", "logs", "brain", ""):
                return part[:8]
    if p.stem.startswith("rollout-") and len(p.stem) > 8:
        return p.stem[-8:]
    return p.stem[:8]


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what in ("home", "reports", "state", "worklog", "memory", "claude_home"):
        print(globals()[what]())
    elif what in ("memory_dirs", "workspace_dirs"):
        print("\n".join(str(d) for d in globals()[what]()))
    elif what == "project":
        print(project(sys.argv[2] if len(sys.argv) > 2 else None))
    elif what == "session_id":
        if len(sys.argv) < 3:
            sys.exit("usage: _aodd_paths.py session_id <transcript>")
        print(session_id(sys.argv[2]))
    elif what == "plans":
        print(plans(sys.argv[2] if len(sys.argv) > 2 else None))
    else:
        sys.exit(
            "usage: _aodd_paths.py home|reports|state|worklog|memory|memory_dirs|workspace_dirs"
            "|project|session_id|claude_home|plans [cwd]"
        )
