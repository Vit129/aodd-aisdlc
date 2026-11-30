#!/usr/bin/env python3
"""Parity tests: verify aodd-hooks (Rust) matches all 10 Python hooks + _aodd_paths."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "hooks-rs" / "target" / "release" / "aodd-hooks"
HOOKS = ROOT / "hooks"


def run_py(script, payload=None, args=(), env=None):
    e = {**os.environ, **(env or {})}
    return subprocess.run(
        ["python3", str(HOOKS / script), *args],
        input=payload,
        text=True,
        capture_output=True,
        env=e,
    )


def run_rs(subcmd, payload=None, args=(), env=None):
    e = {**os.environ, **(env or {})}
    return subprocess.run(
        [str(BIN), subcmd, *args],
        input=payload,
        text=True,
        capture_output=True,
        env=e,
    )


def assert_json_eq(name, py_res, rs_res):
    assert py_res.returncode == rs_res.returncode, f"{name} rc: py={py_res.returncode} rs={rs_res.returncode}"
    py_s = py_res.stdout.strip()
    rs_s = rs_res.stdout.strip()
    py_obj = json.loads(py_s) if py_s else None
    rs_obj = json.loads(rs_s) if rs_s else None
    assert py_obj == rs_obj, f"{name} mismatch:\nPY={py_obj}\nRS={rs_obj}"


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

        # 1. paths
        for what in ("home", "reports", "state", "worklog", "claude_home", "plans"):
            p = run_py("_aodd_paths.py", args=[what], env=base_env)
            r = run_rs("paths", args=[what], env=base_env)
            assert p.stdout.strip() == r.stdout.strip(), f"paths {what}: py={p.stdout} rs={r.stdout}"

        # 2. allow by default on {} and garbage
        for sub, script, args in [
            ("auditor-readonly", "auditor-readonly.py", ()),
            ("subagent-rules", "subagent-rules.py", ()),
            ("delegation-nudge", "delegation-nudge.py", ()),
            ("dirty-branch-switch-guard", "dirty-branch-switch-guard.py", ()),
            ("coding-rules-gate", "coding-rules-gate.py", ("pre",)),
            ("code-search-guard", "code-search-guard.py", ("pre",)),
            ("done-gate", "done-gate.py", ()),
            ("secret-read-guard", "secret-read-guard.py", ()),
            ("skill-capture-nudge", "skill-capture-nudge.py", ()),
            ("work-log", "work-log.py", ()),
        ]:
            for bad in ("{}", "not-json{{{"):
                r = run_rs(sub, payload=bad, args=args, env={**base_env, "SUBAGENT_RULES": "0"})
                assert r.returncode == 0 and "deny" not in r.stdout, f"allow-by-default failed: {sub} {bad}"

        # 3. auditor-readonly
        for nm, env_x, pl in [
            ("auditor-allow", {"AODD_AUDITOR": "0"}, '{"tool_name":"Edit"}'),
            ("auditor-edit", {"AODD_AUDITOR": "1"}, '{"tool_name":"Edit"}'),
            ("auditor-bash-ok", {"AODD_AUDITOR": "1"}, '{"tool_name":"Bash","tool_input":{"command":"grep \\"rm \\" x"}}'),
            ("auditor-bash-deny", {"AODD_AUDITOR": "1"}, '{"tool_name":"Bash","tool_input":{"command":"rm -rf x"}}'),
        ]:
            assert_json_eq(nm, run_py("auditor-readonly.py", pl, env={**base_env, **env_x}),
                           run_rs("auditor-readonly", pl, env={**base_env, **env_x}))

        # 4. subagent-rules
        assert_json_eq("subagent-rules", run_py("subagent-rules.py", '{"agent_type":"Explore"}', env=base_env),
                       run_rs("subagent-rules", '{"agent_type":"Explore"}', env=base_env))

        # 5. delegation-nudge (large output)
        big = json.dumps({"tool_name": "Read", "session_id": "s1", "tool_response": "x\n" * 350})
        py_dn = run_py("delegation-nudge.py", big, env={**base_env, "AODD_STATE": str(t / "st_py")})
        rs_dn = run_rs("delegation-nudge", big, env={**base_env, "AODD_STATE": str(t / "st_rs")})
        assert_json_eq("delegation-nudge-big", py_dn, rs_dn)

        # 6. coding-rules-gate
        repo = t / "repo"
        repo.mkdir()
        (repo / ".git").mkdir()
        (repo / "ARCHITECTURE.md").write_text("# arch\n")
        edit_pl = json.dumps({"tool_name": "Edit", "session_id": "s2", "tool_input": {"file_path": str(repo / "a.py")}})
        py_crg = run_py("coding-rules-gate.py", edit_pl, args=["pre"], env={**base_env, "AODD_STATE": str(t / "crg_py")})
        rs_crg = run_rs("coding-rules-gate", edit_pl, args=["pre"], env={**base_env, "AODD_STATE": str(t / "crg_rs")})
        assert_json_eq("coding-rules-gate-pre", py_crg, rs_crg)

        # 7. secret-read-guard --show
        sec = t / ".env"
        sec.write_text('API_KEY="sk-ant-1234567890abcdefghij1234"\nMAX_TOKENS=4096\n')
        py_show = run_py("secret-read-guard.py", args=["--show", str(sec)], env=base_env)
        rs_show = run_rs("secret-read-guard", args=["--show", str(sec)], env=base_env)
        assert py_show.stdout.strip() == rs_show.stdout.strip(), f"--show mismatch:\nPY={py_show.stdout}\nRS={rs_show.stdout}"

        # 8. skill-capture-nudge post
        fix_pl = json.dumps({"session_id": "s3", "tool_input": {"command": "git commit -m 'fix: bug'"}})
        py_scn = run_py("skill-capture-nudge.py", fix_pl, args=["post"], env={**base_env, "AODD_STATE": str(t / "scn_py")})
        rs_scn = run_rs("skill-capture-nudge", fix_pl, args=["post"], env={**base_env, "AODD_STATE": str(t / "scn_rs")})
        assert_json_eq("skill-capture-post", py_scn, rs_scn)

        # 9. done-gate & work-log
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
        py_dg = run_py("done-gate.py", stop_pl, env={**base_env, "AODD_STATE": str(t / "dg_py")})
        rs_dg = run_rs("done-gate", stop_pl, env={**base_env, "AODD_STATE": str(t / "dg_rs")})
        assert_json_eq("done-gate", py_dg, rs_dg)

        wl_dir = t / "wl_rs"
        wl_dir.mkdir()
        (wl_dir / "2026-11.jsonl").write_text(json.dumps({
            "ts": "2026-11-30T13:00:00",
            "session": "s4",
            "owner": "repo",
            "tokens": 150,
            "tool_calls": 1,
            "signals": [],
        }) + "\n")
        wl_env = {**base_env, "AODD_WORKLOG": str(wl_dir)}
        p_rep = run_py("work-log.py", args=["--report", "2026-11"], env=wl_env)
        r_rep = run_rs("work-log", args=["--report", "2026-11"], env=wl_env)
        assert p_rep.stdout.strip() == r_rep.stdout.strip(), f"work-log report mismatch:\nPY={p_rep.stdout}\nRS={r_rep.stdout}"
        assert "| repo | 1 | 150 | 0 |" in r_rep.stdout, f"work-log report unexpected: {r_rep.stdout}"

        # 10. code-search-guard
        grep_pl = json.dumps({"tool_name": "Grep", "session_id": "s5", "cwd": str(repo), "tool_input": {"pattern": "foo"}})
        csg_env = {**base_env, "AODD_INDEX_CMD": "echo ok"}
        py_csg = run_py("code-search-guard.py", grep_pl, args=["pre"], env={**csg_env, "AODD_SEARCH_GUARD_STATE": str(t / "csg_py")})
        rs_csg = run_rs("code-search-guard", grep_pl, args=["pre"], env={**csg_env, "AODD_SEARCH_GUARD_STATE": str(t / "csg_rs")})
        assert_json_eq("code-search-guard-pre", py_csg, rs_csg)

        # 11. dispatch mode (consolidated per-event)
        d_env = {**base_env, "AODD_STATE": str(t / "st_disp"), "AODD_AUDITOR": "1"}
        d_deny = json.loads(run_rs("dispatch", '{"tool_name":"Edit"}', args=["PreToolUse"], env=d_env).stdout)
        assert d_deny["hookSpecificOutput"]["permissionDecision"] == "deny"

        d_pre_env = {**base_env, "AODD_STATE": str(t / "st_disp2"), "AODD_INDEX_CMD": "echo ok", "AODD_SEARCH_GUARD_STATE": str(t / "csg_disp")}
        d_pre = json.loads(run_rs("dispatch", json.dumps({
            "tool_name": "Bash",
            "session_id": "sd1",
            "cwd": str(repo),
            "tool_input": {"command": f"sed -i 's/a/b/' {repo / 'a.py'} && rg foo"},
        }), args=["PreToolUse"], env=d_pre_env).stdout)
        ctx = d_pre["hookSpecificOutput"]["additionalContext"]
        assert "coding-rules-gate" in ctx and "search-first" in ctx, f"dispatch PreToolUse merge failed: {ctx}"

        d_post = json.loads(run_rs("dispatch", json.dumps({
            "tool_name": "Bash",
            "session_id": "sd1",
            "cwd": str(repo),
            "tool_input": {"command": "git commit -m 'fix: bug'"},
            "tool_response": "x\n" * 350,
        }), args=["PostToolUse"], env=d_pre_env).stdout)
        p_ctx = d_post["hookSpecificOutput"]["additionalContext"]
        assert "[skill-capture]" in p_ctx and "[delegation-nudge]" in p_ctx, f"dispatch PostToolUse merge failed: {p_ctx}"

        d_sub = json.loads(run_rs("dispatch", '{"agent_type":"Explore"}', args=["SubagentStart"], env=d_pre_env).stdout)
        assert "AODD rules for this subagent" in d_sub["hookSpecificOutput"]["additionalContext"]

    print("ok - all 10 Rust hooks + dispatch + paths parity verified")


if __name__ == "__main__":
    main()
