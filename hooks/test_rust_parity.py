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
SWITCHES = ("DONE_GATE_ITEMS", "DONE_GATE_AUDIT", "DONE_GATE_PHANTOM", "DONE_GATE_DOCSYNC", "AODD_DELEGATION_NUDGE")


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


def check_memory_no_vault():
    """Memory hooks with no vault layout (empty HOME, no vault checkout, no vault env) are inert: exit 0, no stdout,
    nothing written under HOME. Each run gets a cleared environment (PATH and HOME only)."""
    with tempfile.TemporaryDirectory() as td:
        home = Path(td)
        proj = home / "code/proj"  # looks like a Personal project, but no vault and no AODD_PERSONAL_ROOT are set
        proj.mkdir(parents=True)
        # GIT_CONFIG_NOSYSTEM + empty HOME: a developer's global trace2/hook config would write .git/ai into the repo
        subprocess.run(["git", "-C", str(proj), "init", "-q", "-b", "main"], check=True, env={"PATH": os.environ.get("PATH", ""), "HOME": str(home), "GIT_CONFIG_NOSYSTEM": "1"})
        (proj / "a.txt").write_text("2\n")  # dirty repo: a configured vault would ask for a memory note on Stop
        legacy = str(proj / "agent-memory/knowledge/x.md")
        before = sorted(home.rglob("*"))
        env = {"PATH": os.environ.get("PATH", ""), "HOME": str(home)}
        cases = [
            (["recall"], {"prompt": "marmotwhistle burrow depth", "cwd": str(proj), "session_id": "n1"}),
            (["write-scan"], {"tool_name": "Write", "session_id": "n1", "tool_input": {"file_path": legacy, "content": "# x\n\nA plain note.\n"}}),
            (["session-start"], {"cwd": str(proj), "session_id": "n1"}),
            (["unified-memory-guard"], {"tool_name": "Write", "tool_input": {"file_path": legacy}}),
            (["agent-memory-guard"], {"tool_name": "Write", "tool_input": {"file_path": legacy}}),
            (["project-memory", "start", "--runtime", "claude"], {"cwd": str(proj), "session_id": "n1"}),
            (["project-memory", "stop", "--runtime", "codex"], {"cwd": str(proj), "session_id": "n1"}),
            (["project-memory", "start"], "not json"),
            (["project-memory", "stop"], ""),
            (["unified-memory-guard"], "garbage"),
            (["recall"], ""),
        ]
        for args, payload in cases:
            text = payload if isinstance(payload, str) else json.dumps(payload)
            r = subprocess.run([str(BIN), "memory", *args], input=text, text=True, capture_output=True, env=env)
            assert r.returncode == 0 and r.stdout == "", f"memory {args}: rc={r.returncode} out={r.stdout!r} err={r.stderr!r}"
        assert sorted(home.rglob("*")) == before, "a no-vault memory hook wrote files"

    # the deprecated agent-memory-guard name denies exactly like unified-memory-guard when the vault exists
    with tempfile.TemporaryDirectory() as td:
        home = Path(td)
        vault = home / "my-memory"
        vault.mkdir(parents=True)
        env = {"PATH": os.environ.get("PATH", ""), "HOME": str(home), "AODD_VAULT_REPO": str(vault), "AODD_PERSONAL_ROOT": str(home / "code")}
        payload = json.dumps({"tool_name": "Write", "tool_input": {"file_path": str(home / "code/proj/agent-memory/knowledge/x.md")}})
        outs = [subprocess.run([str(BIN), "memory", sub], input=payload, text=True, capture_output=True, env=env).stdout
                for sub in ("unified-memory-guard", "agent-memory-guard")]
        assert json.loads(outs[0])["hookSpecificOutput"]["permissionDecision"] == "deny", outs[0]
        assert outs[0] == outs[1], (outs[0], outs[1])


def check_memory_vault_set():
    """AODD_VAULT_REPO = an empty temp dir and AODD_PERSONAL_ROOT = its sibling: the vault hooks work, and they only
    write the vault's gitignored .state/ (never a memory-vault/<project> folder on their own)."""
    with tempfile.TemporaryDirectory() as td:
        home = Path(td)
        personal, vault = home / "code", home / "my-memory"
        proj = personal / "proj"
        proj.mkdir(parents=True)
        vault.mkdir()
        git_env = {"PATH": os.environ.get("PATH", ""), "HOME": str(home), "GIT_CONFIG_NOSYSTEM": "1"}
        subprocess.run(["git", "-C", str(proj), "init", "-q", "-b", "main"], check=True, env=git_env)
        (proj / "a.txt").write_text("1\n")
        subprocess.run(["git", "-C", str(proj), "add", "a.txt"], check=True, env=git_env)
        subprocess.run(["git", "-C", str(proj), "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "i"], check=True, env=git_env)
        env = {**git_env, "AODD_VAULT_REPO": str(vault), "AODD_PERSONAL_ROOT": str(personal)}

        def hook(args, payload):
            r = subprocess.run([str(BIN), "memory", *args], input=json.dumps(payload), text=True, capture_output=True, env=env)
            assert r.returncode == 0, f"memory {args}: {r.stderr}"
            return r.stdout

        before = {p for p in home.rglob("*")}
        start = json.loads(hook(["project-memory", "start", "--runtime", "claude"], {"cwd": str(proj), "session_id": "v1"}))
        assert "# Project memory: proj" in start["hookSpecificOutput"]["additionalContext"]
        (proj / "a.txt").write_text("2\n")  # a change after the snapshot: Stop should ask once for a memory note
        stop = json.loads(hook(["project-memory", "stop", "--runtime", "claude"], {"cwd": str(proj), "session_id": "v1"}))
        assert stop["decision"] == "block", stop
        guard = json.loads(hook(["unified-memory-guard"], {"tool_name": "Write", "tool_input": {"file_path": str(proj / "agent-memory/knowledge/x.md")}}))
        assert guard["hookSpecificOutput"]["permissionDecision"] == "deny", guard
        assert (vault / ".state/project-memory/decisions.log").is_file()
        assert not (vault / "memory-vault").exists(), "a hook created a memory-vault folder on its own"
        changed = {p for p in home.rglob("*") if p not in before and vault / ".state" not in p.parents and p != vault / ".state"}
        assert not changed, f"hooks wrote outside the vault state folder: {sorted(map(str, changed))}"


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
        repo = t / "pathsrepo"
        repo.mkdir()
        (repo / ".git").mkdir()
        transcript = t / "sess" / "abcdef12-3456.jsonl"
        transcript.parent.mkdir()
        transcript.write_text("")
        paths_env = {
            **base_env,
            "AODD_MEMORY": os.pathsep.join([str(t / "m1"), str(t / "m2")]),
            "AODD_WORKSPACE": os.pathsep.join([str(t / "claude"), str(t / "claude" / "rules")]),
        }

        def py_paths(*argv):
            return subprocess.run(["python3", str(HOOKS / "_aodd_paths.py"), *argv], capture_output=True, text=True, env={**os.environ, **paths_env})

        for what in ("home", "reports", "state", "worklog", "claude_home", "memory", "memory_dirs", "workspace_dirs", "plans"):
            p = py_paths(what)
            r = run_rs("paths", args=[what], env=paths_env)
            assert p.stdout.strip() == r.stdout.strip(), f"paths {what}: py={p.stdout!r} rs={r.stdout!r}"
        for what, val in (("project", str(repo)), ("session_id", str(transcript))):
            p = py_paths(what, val)
            r = run_rs("paths", args=[what, val], env=paths_env)
            assert p.stdout.strip() == r.stdout.strip(), f"paths {what}: py={p.stdout!r} rs={r.stdout!r}"

        # 1b. paths parity for linked worktrees and submodules
        wt_in = repo / ".kouen-worktrees" / "feat-a"
        (wt_in / "src").mkdir(parents=True)
        (repo / ".git" / "worktrees" / "feat-a").mkdir(parents=True)
        (repo / ".git" / "worktrees" / "feat-a" / "commondir").write_text("../..\n")
        (wt_in / ".git").write_text("gitdir: ../../.git/worktrees/feat-a\n")
        wt_ext = t / "ext-wt"
        wt_ext.mkdir()
        (repo / ".git" / "worktrees" / "ext").mkdir(parents=True)
        (wt_ext / ".git").write_text(f"gitdir: {repo}/.git/worktrees/ext\n")
        sub = repo / "vendor" / "mysub"
        sub.mkdir(parents=True)
        (repo / ".git" / "modules" / "mysub").mkdir(parents=True)
        (sub / ".git").write_text("gitdir: ../../.git/modules/mysub\n")
        wt_plans_env = {**paths_env, "AODD_PLANS": str(t / "{project}/plans")}
        for target_dir, expected_proj in ((wt_in / "src", "pathsrepo"), (wt_ext, "pathsrepo"), (sub, "mysub")):
            p_proj = subprocess.run(["python3", str(HOOKS / "_aodd_paths.py"), "project", str(target_dir)], capture_output=True, text=True, env={**os.environ, **wt_plans_env})
            r_proj = run_rs("paths", args=["project", str(target_dir)], env=wt_plans_env)
            assert p_proj.stdout.strip() == expected_proj and p_proj.stdout.strip() == r_proj.stdout.strip(), (target_dir, p_proj.stdout, r_proj.stdout)
            p_pl = subprocess.run(["python3", str(HOOKS / "_aodd_paths.py"), "plans", str(target_dir)], capture_output=True, text=True, env={**os.environ, **wt_plans_env})
            r_pl = run_rs("paths", args=["plans", str(target_dir)], env=wt_plans_env)
            assert p_pl.stdout.strip() == r_pl.stdout.strip(), (target_dir, p_pl.stdout, r_pl.stdout)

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
        # TC-MPS-01/05: model and effort come from rules/effort/models.json; unreadable policy names only the tier
        policy = ROOT / "rules" / "effort" / "models.json"
        dn_pol = json.loads(run_rs("delegation-nudge", big, env={**base_env, "AODD_STATE": str(t / "st_pol"), "AODD_MODELS_FILE": str(policy)}).stdout)
        assert "haiku" in dn_pol["hookSpecificOutput"]["additionalContext"] and "effort `medium`" in dn_pol["hookSpecificOutput"]["additionalContext"]
        bad = t / "broken-models.json"
        bad.write_text("{not json")
        for model_file in (bad, t / "missing-models.json"):
            r_bad = run_rs("delegation-nudge", big, env={**base_env, "AODD_STATE": str(t / f"st_{model_file.name}"), "AODD_MODELS_FILE": str(model_file)})
            assert r_bad.returncode == 0 and "small-tier subagent" in json.loads(r_bad.stdout)["hookSpecificOutput"]["additionalContext"] and "haiku" not in r_bad.stdout
        # TC-MPS-24: the git/release guard names the small-tier model from the policy; [model-override: user] passes; unreadable policy never blocks
        ops = lambda model, prompt, mf=policy: run_rs("dispatch", json.dumps({"tool_name": "Agent", "session_id": "s9", "tool_input": {"model": model, "prompt": prompt}}), args=["PreToolUse"], env={**base_env, "AODD_MODELS_FILE": str(mf)}).stdout
        assert "go to haiku" in json.loads(ops("sonnet", "gh release create v1"))["hookSpecificOutput"]["permissionDecisionReason"]
        assert "permissionDecision" not in ops("haiku", "gh release create v1") and "permissionDecision" not in ops("sonnet", "git push [model-override: user]")
        assert "permissionDecision" not in ops("sonnet", "git push", bad)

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
        (wl_dir / "2026-11-22-28.jsonl").write_text(json.dumps({
            "ts": "2026-11-25T10:00:00", "session": "s5", "owner": "repo", "tokens": 50, "tool_calls": 1, "signals": [],
        }) + "\n")
        r_rep = run_rs("work-log", args=["--report", "2026-11"], env={**base_env, "AODD_WORKLOG": str(wl_dir)})
        assert "| repo | 2 | 200 | 0 |" in r_rep.stdout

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
        assert "[delegation-nudge]" in p_ctx and "[skill-capture]" not in p_ctx

        d_sub = json.loads(run_rs("dispatch", '{"agent_type":"Explore"}', args=["SubagentStart"], env=d_pre_env).stdout)
        assert "AODD rules for this subagent" in d_sub["hookSpecificOutput"]["additionalContext"]

    check_memory_no_vault()
    check_memory_vault_set()

    print("ok - all 10 Rust hooks + dispatch + paths verified")


if __name__ == "__main__":
    main()
