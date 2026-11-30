"""The names other tools (scripts, optional modules) import from shared Python modules. Removing or renaming one is a breaking change."""
import importlib.util, inspect, os, subprocess, tempfile
from pathlib import Path

os.environ["AODD_HOME"] = tempfile.mkdtemp()
here = Path(__file__).resolve().parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, str(path))
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
    return m


c = load("c", here.parent / "scripts" / "check_agy_proposal.py")
assert len(inspect.signature(c.problems).parameters) == 1, "check_agy_proposal.problems(text)"

p = load("p", here / "_aodd_paths.py")
for name in ("home", "reports", "state", "plans", "project", "worklog", "memory", "memory_dirs", "claude_home", "workspace_dirs", "session_id"):
    assert callable(getattr(p, name)), f"_aodd_paths.{name} is public API"

s = load("s", here / "_aodd_secrets.py")
assert hasattr(s, "SECRET_PATTERNS") and len(s.SECRET_PATTERNS) >= 10

bin_path = here.parent / "hooks-rs" / "target" / "release" / "aodd-hooks"
assert bin_path.is_file()
for sub in ("paths", "dispatch", "auditor-readonly", "secret-read-guard", "coding-rules-gate",
            "dirty-branch-switch-guard", "code-search-guard", "done-gate", "skill-capture-nudge",
            "work-log", "delegation-nudge", "subagent-rules"):
    r = subprocess.run([str(bin_path), sub], input="{}", capture_output=True, text=True)
    assert r.returncode in (0, 1), (sub, r.returncode)
print("ok")
