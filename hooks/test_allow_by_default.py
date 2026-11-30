#!/usr/bin/env python3
"""Allow by default: no hook may block. Every hook CLI, in every registered mode, fed `{}`, garbage and a
plain `ls` payload, exits 0 and prints nothing or JSON without a deny / block.
Run: python3 hooks/test_allow_by_default.py"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HOOKS = Path(__file__).resolve().parent
ROOT = HOOKS.parent
BIN = ROOT / "hooks-rs" / "target" / "release" / "aodd-hooks"
RUST_CLI = [
    ("auditor-readonly", [""]),
    ("secret-read-guard", [""]),
    ("coding-rules-gate", ["pre", "post"]),
    ("dirty-branch-switch-guard", [""]),
    ("code-search-guard", ["pre", "post", "stop"]),
    ("skill-capture-nudge", ["", "post"]),
    ("done-gate", [""]),
    ("delegation-nudge", [""]),
    ("work-log", [""]),
    ("dispatch", ["PreToolUse", "PostToolUse", "Stop", "SubagentStart"]),
]
PY_CLI = [
    (ROOT / "optional/agent-memory/hooks/memory-write-scan.py", [""]),
]
ADAPTER = ROOT / "adapters/antigravity-hook-adapter.py"
T = tempfile.mkdtemp()
ENV = {k: v for k, v in os.environ.items() if not k.startswith("AODD_") and k not in ("AODD_AUDITOR", "CLAUDE_SKILL_CAPTURE", "DONE_GATE_AUDIT")}
ENV.update(AODD_HOME=T, HOME=T)
LS = {"session_id": "allow-1", "tool_name": "Bash", "tool_input": {"command": "ls"}, "cwd": T, "transcript_path": f"{T}/none.jsonl"}
INPUTS = ["{}", "not json at all", "", json.dumps(LS)]


def blocks(out):
    try:
        o = json.loads(out)
    except ValueError:
        return True
    hs = o.get("hookSpecificOutput") or {}
    return hs.get("permissionDecision") == "deny" or o.get("decision") in ("block", "deny", "continue")


for sub, modes in RUST_CLI:
    for mode in modes:
        for text in INPUTS:
            r = subprocess.run([str(BIN), sub, *([mode] if mode else [])], input=text, capture_output=True, text=True,
                               env=ENV, cwd=T)
            assert r.returncode == 0, (sub, mode, text[:20], r.returncode, r.stderr[-200:])
            assert not r.stdout.strip() or not blocks(r.stdout), (sub, mode, text[:20], r.stdout[:200])

for script, modes in PY_CLI:
    for mode in modes:
        for text in INPUTS:
            r = subprocess.run([sys.executable, str(script), *([mode] if mode else [])], input=text, capture_output=True, text=True,
                               env=ENV, cwd=T)
            assert r.returncode == 0, (script.name, mode, text[:20], r.returncode, r.stderr[-200:])
            assert not r.stdout.strip() or not blocks(r.stdout), (script.name, mode, text[:20], r.stdout[:200])

for mode in ("pre", "post", "stop"):
    for text in INPUTS:
        r = subprocess.run([sys.executable, str(ADAPTER), mode], input=text, capture_output=True, text=True, env=ENV, cwd=T)
        assert r.returncode == 0 and not blocks(r.stdout), (mode, text[:20], r.stdout[:200])
print("ok - every hook allows by default")
