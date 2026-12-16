"""The names other tools (scripts, optional modules) import from the shared Python path resolver. Removing or renaming one is a breaking change."""
import importlib.util, os, subprocess, tempfile
from pathlib import Path

os.environ["AODD_HOME"] = tempfile.mkdtemp()
here = Path(__file__).resolve().parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, str(path))
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
    return m


p = load("p", here / "_aodd_paths.py")
for name in ("home", "reports", "state", "plans", "project", "worklog", "memory", "memory_dirs", "claude_home", "workspace_dirs", "session_id"):
    assert callable(getattr(p, name)), f"_aodd_paths.{name} is public API"

bin_path = here.parent / "hooks-rs" / "target" / "release" / "aodd-hooks"
assert bin_path.is_file()
for sub in ("paths", "dispatch", "auditor-readonly", "secret-read-guard", "coding-rules-gate",
            "dirty-branch-switch-guard", "code-search-guard", "done-gate",
            "work-log", "delegation-nudge", "subagent-rules", "check-agy-proposal", "secret-scan"):
    r = subprocess.run([str(bin_path), sub], input="{}", capture_output=True, text=True)
    assert r.returncode in (0, 1), (sub, r.returncode)
r = subprocess.run([str(bin_path), "memory", "resolve", "/"], capture_output=True, text=True)
assert r.returncode == 3 and '"memory_dir":null' in r.stdout, (r.returncode, r.stdout)
r = subprocess.run([str(bin_path), "memory", "notes", "list", "--vault", "/nonexistent"], capture_output=True, text=True)
assert r.returncode == 2 and r.stdout.startswith("error: central memory repo is not cloned"), (r.returncode, r.stdout)
r = subprocess.run([str(bin_path), "memory", "mcp"], input='{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n', capture_output=True, text=True)
assert all(f'"{t}"' in r.stdout for t in ('memory_write', 'memory_neighbors', 'wiki_query', 'wiki_write', 'search', 'project_search')), r.stdout[:200]
print("ok")
