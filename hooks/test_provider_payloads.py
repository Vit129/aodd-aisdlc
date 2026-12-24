#!/usr/bin/env python3
"""Security hooks behave the same for every provider and for main and subagent sessions: Claude main,
Claude subagent (agent_id / agent_type), Codex (extra turn fields) and Antigravity (via aodd-hooks agy).
Run: python3 hooks/test_provider_payloads.py"""
import json, os, subprocess, tempfile
from pathlib import Path

HOOKS = Path(__file__).resolve().parent
BIN = HOOKS.parent / "hooks-rs" / "target" / "release" / "aodd-hooks"
T = Path(tempfile.mkdtemp()).resolve()
env = T / ".env"; env.write_text('KEY="sk-abcdefghijklmnopqrstuvwx"\n')
(T / ".git").mkdir()
ENV = {k: v for k, v in os.environ.items() if not k.startswith("AODD_")}
ENV.update(AODD_HOME=str(T / "home"), AODD_STATE=str(T / "state"), AODD_SEARCH_GUARD_STATE=str(T / "gstate"), AODD_INDEX_CMD="python3 -c pass {root}", HOME=str(T))


def run(subcmd, payload, *args):
    p = subprocess.run([str(BIN), subcmd, *args], input=json.dumps(payload), capture_output=True, text=True, env=ENV, timeout=30)
    assert p.returncode == 0, (subcmd, p.stderr)
    return json.loads(p.stdout) if p.stdout.strip() else None


def run_agy(event, payload):  # Antigravity goes through the binary's agy adapter, not a Claude-shaped hook
    p = subprocess.run([str(BIN), "agy", event], input=json.dumps(payload), capture_output=True, text=True, env=ENV, timeout=30)
    assert p.returncode == 0, p.stderr
    return json.loads(p.stdout)


base = {"cwd": str(T), "tool_name": "Bash", "tool_input": {"command": f"cat {env}"}}
shapes = {
    "claude-main": {**base, "session_id": "m1"},
    "claude-subagent": {**base, "session_id": "m2", "agent_id": "a1", "agent_type": "general-purpose"},
    "codex": {**base, "session_id": "m3", "turn_id": "t1", "model": "gpt-5", "hook_event_name": "PreToolUse"},
}

for name, pl in shapes.items():
    out = run("secret-read-guard", pl)
    assert out and out["hookSpecificOutput"]["permissionDecision"] == "deny", name
    safe = {**pl, "session_id": pl["session_id"] + "x", "tool_input": {"command": "ls"}}
    assert run("secret-read-guard", safe) is None, name
    raw = {**pl, "session_id": pl["session_id"] + "g", "tool_input": {"command": "grep -rn foo src"}}
    out = run("code-search-guard", raw, "pre")
    assert out and "permissionDecision" not in out["hookSpecificOutput"], name
    assert run("code-search-guard", raw, "pre") is None, name
agy = {"session_id": "m4", "workspacePaths": [str(T)], "toolCall": {"name": "run_command", "args": {"CommandLine": f"cat {env}"}}}
assert run_agy("pre", agy)["decision"] == "deny"
assert run_agy("pre", {**agy, "session_id": "m4x", "toolCall": {"name": "run_command", "args": {"CommandLine": "ls"}}})["decision"] == "allow"
# the installed matcher is "*", so these reach dispatch; dispatch must pass them to the guard
for tool, inp, key in (("Grep", {"pattern": "K", "path": str(env)}, "permissionDecision"),
                       ("NotebookEdit", {"notebook_path": str(T / "secrets.ipynb")}, "permissionDecision")):
    out = run("dispatch", {"cwd": str(T), "session_id": "d-" + tool, "tool_name": tool, "tool_input": inp}, "PreToolUse")
    assert out and "secret-read-guard" in json.dumps(out) and key in out["hookSpecificOutput"], (tool, out)
print("ok")
