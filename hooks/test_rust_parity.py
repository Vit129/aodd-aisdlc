#!/usr/bin/env python3
"""Integration tests for aodd-hooks binary (all 10 core hooks + dispatch + paths)."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "hooks-rs" / "target" / "release" / "aodd-hooks"
HOOKS = ROOT / "hooks"


# user-shell switches that silence a hook; a developer's DONE_GATE_ITEMS=0 must not change the expected output
SWITCHES = ("DONE_GATE_ITEMS", "DONE_GATE_AUDIT", "AODD_DELEGATION_NUDGE")


def run_rs(subcmd, payload=None, args=(), env=None):
    inherited = {k: v for k, v in os.environ.items() if k not in SWITCHES}
    e = {**inherited, **(env or {})}
    return subprocess.run(
        [str(BIN), subcmd, *args],
        input=payload,
        text=True,
        capture_output=True,
        env=e,
    )


def main():
    assert BIN.is_file(), f"Missing Rust binary: {BIN}"
    with tempfile.TemporaryDirectory() as td:
        t = Path(td)
        base_env = {
            "AODD_HOME": str(t / "aodd"),
            "AODD_STATE": str(t / "state"),
            "AODD_REPORTS": str(t / "reports"),
            "AODD_WORKLOG": str(t / "worklog"),
            "CLAUDE_HOME": str(t / "claude"),
        }
        (t / "claude" / "rules").mkdir(parents=True)
        (t / "claude" / "rules" / "coding.md").write_text("# coding\n")

        # 1. paths vs _aodd_paths.py
        for what in ("home", "reports", "state", "worklog", "claude_home", "plans"):
            p = subprocess.run(["python3", str(HOOKS / "_aodd_paths.py"), what], capture_output=True, text=True, env={**os.environ, **base_env})
            r = run_rs("paths", args=[what], env=base_env)
            assert p.stdout.strip() == r.stdout.strip(), f"paths {what}: py={p.stdout} rs={r.stdout}"

        # 2. auditor-readonly
        assert run_rs("auditor-readonly", '{"tool_name":"Edit"}', env={**base_env, "AODD_AUDITOR": "0"}).stdout.strip() == ""
        deny_ed = json.loads(run_rs("auditor-readonly", '{"tool_name":"Edit"}', env={**base_env, "AODD_AUDITOR": "1"}).stdout)
        assert deny_ed["hookSpecificOutput"]["permissionDecision"] == "deny"
        assert run_rs("auditor-readonly", '{"tool_name":"Bash","tool_input":{"command":"grep \\"rm \\" x"}}', env={**base_env, "AODD_AUDITOR": "1"}).stdout.strip() == ""
        deny_rm = json.loads(run_rs("auditor-readonly", '{"tool_name":"Bash","tool_input":{"command":"rm -rf x"}}', env={**base_env, "AODD_AUDITOR": "1"}).stdout)
        assert deny_rm["hookSpecificOutput"]["permissionDecision"] == "deny"

        # 3. subagent-rules
        sub_out = json.loads(run_rs("subagent-rules", '{"agent_type":"Explore"}', env=base_env).stdout)
        assert "AODD rules for this subagent" in sub_out["hookSpecificOutput"]["additionalContext"]

        # 4. delegation-nudge
        big = json.dumps({"tool_name": "Read", "session_id": "s1", "tool_response": "x\n" * 350})
        dn_out = json.loads(run_rs("delegation-nudge", big, env={**base_env, "AODD_STATE": str(t / "st_rs")}).stdout)
        assert "[delegation-nudge]" in dn_out["hookSpecificOutput"]["additionalContext"]

        # 5. coding-rules-gate
        repo = t / "repo"
        repo.mkdir()
        (repo / ".git").mkdir()
        (repo / "ARCHITECTURE.md").write_text("# arch\n")
        edit_pl = json.dumps({"tool_name": "Edit", "session_id": "s2", "tool_input": {"file_path": str(repo / "a.py")}})
        crg_out = json.loads(run_rs("coding-rules-gate", edit_pl, args=["pre"], env={**base_env, "AODD_STATE": str(t / "crg_rs")}).stdout)
        assert "coding-rules-gate" in crg_out["hookSpecificOutput"]["additionalContext"]

        # 6. secret-read-guard --show
        sec = t / ".env"
        sec.write_text('API_KEY="sk-ant-1234567890abcdefghij1234"\nMAX_TOKENS=4096\n')
        rs_show = run_rs("secret-read-guard", args=["--show", str(sec)], env=base_env).stdout
        assert 'API_KEY="***"' in rs_show and "MAX_TOKENS=4096" in rs_show and "sk-ant-" not in rs_show

        # 7. skill-capture-nudge post
        fix_pl = json.dumps({"session_id": "s3", "tool_input": {"command": "git commit -m 'fix: bug'"}})
        scn_out = json.loads(run_rs("skill-capture-nudge", fix_pl, args=["post"], env={**base_env, "AODD_STATE": str(t / "scn_rs")}).stdout)
        assert "[skill-capture]" in scn_out["hookSpecificOutput"]["additionalContext"]

        # 8. done-gate & work-log
        prog = repo / "ai-sdlc-task-progress.md"
        prog.write_text("- [ ] pending task\n")
        tr = t / "transcript.jsonl"
        tr.write_text(json.dumps({
            "type": "assistant",
            "message": {
                "usage": {"input_tokens": 100, "output_tokens": 50},
                "content": [{"type": "tool_use", "name": "Edit", "input": {"file_path": str(prog)}}],
            },
        }) + "\n")
        stop_pl = json.dumps({"session_id": "s4", "transcript_path": str(tr), "cwd": str(repo)})
        dg_out = json.loads(run_rs("done-gate", stop_pl, env={**base_env, "AODD_STATE": str(t / "dg_rs")}).stdout)
        assert "[done-gate]" in dg_out["systemMessage"]

        wl_dir = t / "wl_rs"
        wl_dir.mkdir()
        (wl_dir / "2026-11.jsonl").write_text(json.dumps({
            "ts": "2026-11-30T13:00:00", "session": "s4", "owner": "repo", "tokens": 150, "tool_calls": 1, "signals": [],
        }) + "\n")
        r_rep = run_rs("work-log", args=["--report", "2026-11"], env={**base_env, "AODD_WORKLOG": str(wl_dir)})
        assert "| repo | 1 | 150 | 0 |" in r_rep.stdout

        # 9. code-search-guard
        grep_pl = json.dumps({"tool_name": "Grep", "session_id": "s5", "cwd": str(repo), "tool_input": {"pattern": "foo"}})
        csg_env = {**base_env, "AODD_INDEX_CMD": "echo ok", "AODD_SEARCH_GUARD_STATE": str(t / "csg_rs")}
        csg_out = json.loads(run_rs("code-search-guard", grep_pl, args=["pre"], env=csg_env).stdout)
        assert "search-first" in csg_out["hookSpecificOutput"]["additionalContext"]

        # 10. dispatch mode
        d_deny = json.loads(run_rs("dispatch", '{"tool_name":"Edit"}', args=["PreToolUse"], env={**base_env, "AODD_AUDITOR": "1"}).stdout)
        assert d_deny["hookSpecificOutput"]["permissionDecision"] == "deny"

        d_pre_env = {**base_env, "AODD_STATE": str(t / "st_disp"), "AODD_INDEX_CMD": "echo ok", "AODD_SEARCH_GUARD_STATE": str(t / "csg_disp")}
        d_pre = json.loads(run_rs("dispatch", json.dumps({
            "tool_name": "Bash", "session_id": "sd1", "cwd": str(repo),
            "tool_input": {"command": f"sed -i 's/a/b/' {repo / 'a.py'} && rg foo"},
        }), args=["PreToolUse"], env=d_pre_env).stdout)
        ctx = d_pre["hookSpecificOutput"]["additionalContext"]
        assert "coding-rules-gate" in ctx and "search-first" in ctx

        d_post = json.loads(run_rs("dispatch", json.dumps({
            "tool_name": "Bash", "session_id": "sd1", "cwd": str(repo),
            "tool_input": {"command": "git commit -m 'fix: bug'"}, "tool_response": "x\n" * 350,
        }), args=["PostToolUse"], env=d_pre_env).stdout)
        p_ctx = d_post["hookSpecificOutput"]["additionalContext"]
        assert "[skill-capture]" in p_ctx and "[delegation-nudge]" in p_ctx

        d_sub = json.loads(run_rs("dispatch", '{"agent_type":"Explore"}', args=["SubagentStart"], env=d_pre_env).stdout)
        assert "AODD rules for this subagent" in d_sub["hookSpecificOutput"]["additionalContext"]

    print("ok - all 10 Rust hooks + dispatch + paths verified")


if __name__ == "__main__":
    main()
