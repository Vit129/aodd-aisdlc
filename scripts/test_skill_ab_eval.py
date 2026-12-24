#!/usr/bin/env python3
"""Unit tests for scripts/skill_ab_eval.py using a stub CLI (no network, no real claude)."""
import json
import os
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "skill_ab_eval.py"
sys.path.insert(0, str(ROOT / "scripts"))
import skill_ab_eval  # noqa: E402


def _write_stub(path, body):
    path.write_text("#!/usr/bin/env python3\n" + body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IEXEC)


def _run_eval(cases_path, env, *extra_args):
    return subprocess.run(
        [sys.executable, str(SCRIPT), str(cases_path), *extra_args],
        capture_output=True, text=True, env=env,
    )


def _assert_settings_only_diff(w_args, wo_args, skill, expect_accept_edits):
    for label, args in (("with", w_args), ("without", wo_args)):
        assert "--disable-slash-commands" not in args, (label, args)
        assert "--setting-sources" not in args, (label, args)
        has_perm = "--permission-mode" in args
        assert has_perm == expect_accept_edits, (label, args)
        if expect_accept_edits:
            pi = args.index("--permission-mode")
            assert args[pi + 1] == "acceptEdits", (label, args)
    assert "--settings" not in w_args, w_args
    si = wo_args.index("--settings")
    assert json.loads(wo_args[si + 1]) == {"skillOverrides": {skill: "off"}}, wo_args
    assert wo_args[:si] + wo_args[si + 2:] == w_args, (w_args, wo_args)


def main():
    # parse_output: stream-json takes the FINAL result event, plus single-JSON and plain-text fallbacks.
    stream = "\n".join([
        json.dumps({"type": "result", "result": "stale", "usage": {"input_tokens": 10}}),
        json.dumps({"type": "assistant", "message": {"content": []}}),
        json.dumps({"type": "result", "result": "final", "usage": {"input_tokens": 40, "output_tokens": 20}}),
    ])
    assert skill_ab_eval.parse_output(stream) == ("final", 60)
    assert skill_ab_eval.parse_output(json.dumps({"result": "single", "usage": {"input_tokens": 25}})) == ("single", 25)
    assert skill_ab_eval.parse_output("plain text answer") == ("plain text answer", 0)

    with tempfile.TemporaryDirectory() as td:
        t = Path(td)
        arg_log = t / "args.jsonl"
        cwd_log = t / "cwds.jsonl"
        stub = t / "stub_cli.py"
        _write_stub(
            stub,
            "import json, os, sys\n"
            "from pathlib import Path\n"
            "args = sys.argv[1:]\n"
            "no_skill = '--settings' in args\n"
            "prompt = args[-1]\n"
            f"with open({str(arg_log)!r}, 'a', encoding='utf-8') as f:\n"
            "    f.write(json.dumps({'prompt': prompt, 'no_skill': no_skill, 'args': args}) + '\\n')\n"
            f"with open({str(cwd_log)!r}, 'a', encoding='utf-8') as f:\n"
            "    f.write(json.dumps({'prompt': prompt, 'no_skill': no_skill, 'cwd': os.getcwd()}) + '\\n')\n"
            "def emit(skill, text, tokens=None, open_skill=True):\n"
            "    if open_skill and not no_skill:\n"
            "        print(json.dumps({'type': 'assistant', 'message': {'content': [\n"
            "            {'type': 'tool_use', 'name': 'Skill', 'input': {'skill': skill}}]}}))\n"
            "    ev = {'type': 'result', 'result': text}\n"
            "    if tokens is not None:\n"
            "        ev['usage'] = {'input_tokens': tokens}\n"
            "    print(json.dumps(ev))\n"
            "if 'KEEP_CASE' in prompt:\n"
            "    emit('helpful-skill', 'ok rate_limit' if not no_skill else 'missing', 200 if not no_skill else 100)\n"
            "elif 'PRUNE_CASE' in prompt:\n"
            "    emit('bloat-skill', 'ok done', 300 if not no_skill else 150)\n"
            "elif 'BOTH_FAIL' in prompt:\n"
            "    emit('failing-skill', 'wrong', 120 if not no_skill else 100)\n"
            "elif 'NO_TOK' in prompt:\n"
            "    emit('notok-skill', 'ok done', tokens=None if no_skill else 100)\n"
            "elif 'UNOPENED' in prompt:\n"
            "    emit('unopened-skill', 'ok done' if not no_skill else 'missing', 200, open_skill=False)\n"
            "elif 'ISOLATE' in prompt:\n"
            "    if not no_skill:\n"
            "        Path('marker.txt').write_text('from-with', encoding='utf-8')\n"
            "    emit('iso-skill', 'ok done', 150 if not no_skill else 100)\n"
            "elif 'WORKDIR' in prompt:\n"
            "    if not no_skill:\n"
            "        Path('extra.txt').write_text('temp-only', encoding='utf-8')\n"
            "    emit('wd-skill', 'ok done' if not no_skill else 'missing', 150 if not no_skill else 100)\n"
            "elif 'TIMEOUT_CMD' in prompt:\n"
            "    emit('slow-skill', 'ok done', 150 if not no_skill else 100)\n"
            "elif 'ONE_SIDE_ERR' in prompt and not no_skill:\n"
            "    emit('one-err-skill', 'ok done', 100)\n"
            "elif 'EXIT_ERR' in prompt or 'ONE_SIDE_ERR' in prompt:\n"
            "    sys.stderr.write('boom\\n')\n"
            "    sys.exit(2)\n",
        )

        # Fixture directory for workdir copy test.
        wd = t / "fixture_dir"
        wd.mkdir()
        (wd / "hello.txt").write_text("from-workdir\n", encoding="utf-8")

        cases = t / "cases.json"
        cases.write_text(json.dumps([
            {"id": "k1", "skill": "helpful-skill", "prompt": "KEEP_CASE test", "expect_regex": "rate_limit"},
            {"id": "p1", "skill": "bloat-skill", "prompt": "PRUNE_CASE test", "expect_regex": "done"},
            {"id": "f1", "skill": "failing-skill", "prompt": "BOTH_FAIL test", "expect_regex": "never-matches"},
            {"id": "nt1", "skill": "notok-skill", "prompt": "NO_TOK test", "expect_regex": "done"},
            {"id": "u1", "skill": "unopened-skill", "prompt": "UNOPENED test", "expect_regex": "done"},
            {"id": "iso1", "skill": "iso-skill", "prompt": "ISOLATE test", "check_cmd": "test -f marker.txt"},
            {"id": "wd1", "skill": "wd-skill", "prompt": "WORKDIR test", "workdir": "fixture_dir",
             "check_cmd": "grep -qx from-workdir hello.txt"},
            {"id": "err1", "skill": "err-skill", "prompt": "EXIT_ERR test", "expect_regex": "done"},
            {"id": "err2", "skill": "one-err-skill", "prompt": "ONE_SIDE_ERR test", "expect_regex": "done"},
        ]), encoding="utf-8")

        env = {**os.environ, "AODD_AB_CMD": f"{sys.executable} {stub}"}
        proc = _run_eval(cases, env, "--json")
        assert proc.returncode == 0, proc.stderr
        data = json.loads(proc.stdout)

        # KEEP
        hk = data["helpful-skill"]
        assert hk["verdict"] == "KEEP" and hk["reason"], hk
        assert hk["with_skill"]["passes"] == 1 and hk["without_skill"]["passes"] == 0
        assert hk["cases"][0]["with_skill"]["skill_opened"] is True
        assert hk["cases"][0]["with_skill"]["error"] is None

        # PRUNE_CANDIDATE (equal passes, more tokens)
        bp = data["bloat-skill"]
        assert bp["verdict"] == "PRUNE_CANDIDATE" and bp["reason"], bp
        assert bp["with_skill"]["passes"] == 1 and bp["without_skill"]["passes"] == 1
        assert bp["with_skill"]["tokens"] == 300 and bp["without_skill"]["tokens"] == 150

        # Both fail -> INCONCLUSIVE
        bf = data["failing-skill"]
        assert bf["verdict"] == "INCONCLUSIVE" and "0 runs" in bf["reason"], bf
        assert bf["with_skill"]["passes"] == 0 and bf["without_skill"]["passes"] == 0
        assert bf["with_skill"]["errors"] == 0 and bf["without_skill"]["errors"] == 0

        # Missing token data on one side with equal passes -> INCONCLUSIVE
        nt = data["notok-skill"]
        assert nt["verdict"] == "INCONCLUSIVE" and "token" in nt["reason"], nt
        assert nt["with_skill"]["passes"] == 1 and nt["without_skill"]["passes"] == 1
        assert nt["without_skill"]["tokens"] == 0

        # Skill never opened -> INCONCLUSIVE even when with side passed more
        un = data["unopened-skill"]
        assert un["verdict"] == "INCONCLUSIVE" and "opened" in un["reason"], un
        assert un["cases"][0]["with_skill"]["skill_opened"] is False

        # Isolation: marker.txt written by with side is NOT visible to without side
        iso = data["iso-skill"]
        assert iso["with_skill"]["passes"] == 1, iso
        assert iso["without_skill"]["passes"] == 0, iso
        assert iso["verdict"] == "KEEP", iso

        # workdir copied into each temp cwd, original fixture dir untouched
        wdr = data["wd-skill"]
        assert wdr["with_skill"]["passes"] == 1, wdr
        assert wdr["without_skill"]["passes"] == 1, wdr
        assert not (wd / "extra.txt").exists(), "workdir must be copied, not used in place"

        # Non-zero exit recorded separately as execution error -> INCONCLUSIVE
        er = data["err-skill"]
        assert er["verdict"] == "INCONCLUSIVE", er
        assert er["with_skill"]["errors"] == 1 and er["without_skill"]["errors"] == 1, er
        assert "exit 2" in er["cases"][0]["with_skill"]["error"], er

        # An error on one side only must not read as a win for the other
        oe = data["one-err-skill"]
        assert oe["with_skill"]["passes"] == 1 and oe["without_skill"]["errors"] == 1, oe
        assert oe["verdict"] == "INCONCLUSIVE" and "error" in oe["reason"], oe

        # Command lines differ only by --settings pair; --permission-mode acceptEdits only with check_cmd
        logged = [json.loads(line) for line in arg_log.read_text(encoding="utf-8").splitlines()]
        by_prompt = {}
        for rec in logged:
            by_prompt.setdefault(rec["prompt"], {})[rec["no_skill"]] = rec["args"]
        _assert_settings_only_diff(by_prompt["KEEP_CASE test"][False], by_prompt["KEEP_CASE test"][True], "helpful-skill", False)
        _assert_settings_only_diff(by_prompt["ISOLATE test"][False], by_prompt["ISOLATE test"][True], "iso-skill", True)
        _assert_settings_only_diff(by_prompt["WORKDIR test"][False], by_prompt["WORKDIR test"][True], "wd-skill", True)

        # Every run got its own temp cwd and it was removed afterwards
        cwds = [json.loads(line) for line in cwd_log.read_text(encoding="utf-8").splitlines()]
        iso_cwds = {r["no_skill"]: r["cwd"] for r in cwds if r["prompt"] == "ISOLATE test"}
        assert iso_cwds[False] != iso_cwds[True], iso_cwds
        for r in cwds:
            assert not Path(r["cwd"]).exists(), f"temp cwd leaked: {r['cwd']}"

        # Human-readable table mode shows verdicts and errors
        txt = _run_eval(cases, env)
        assert txt.returncode == 0, txt.stderr
        assert "KEEP" in txt.stdout and "PRUNE_CANDIDATE" in txt.stdout and "INCONCLUSIVE" in txt.stdout, txt.stdout
        assert "1 err" in txt.stdout, txt.stdout

        # check_cmd timeout counts as not passed and does not crash
        timeout_cases = t / "timeout_cases.json"
        timeout_cases.write_text(json.dumps([
            {"id": "t1", "skill": "slow-skill", "prompt": "TIMEOUT_CMD test", "check_cmd": "sleep 5"},
        ]), encoding="utf-8")
        t0 = time.monotonic()
        tp = _run_eval(timeout_cases, env, "--json", "--check-timeout", "0.2")
        elapsed = time.monotonic() - t0
        assert tp.returncode == 0, tp.stderr
        assert elapsed < 3.0, f"check_cmd timeout was too slow: {elapsed:.2f}s"
        tdata = json.loads(tp.stdout)["slow-skill"]
        assert tdata["with_skill"]["passes"] == 0 and tdata["without_skill"]["passes"] == 0, tdata
        assert tdata["with_skill"]["errors"] == 0 and tdata["without_skill"]["errors"] == 0, tdata
        assert tdata["verdict"] == "INCONCLUSIVE", tdata

        # CLI missing -> execution error recorded, INCONCLUSIVE, does not crash
        missing_cases = t / "missing_cases.json"
        missing_cases.write_text(json.dumps([
            {"id": "m1", "skill": "missing-cli", "prompt": "MISS test", "expect_regex": "ok"},
        ]), encoding="utf-8")
        missing_env = {**os.environ, "AODD_AB_CMD": str(t / "no-such-cli")}
        mp = _run_eval(missing_cases, missing_env, "--json")
        assert mp.returncode == 0, mp.stderr
        mdata = json.loads(mp.stdout)["missing-cli"]
        assert mdata["verdict"] == "INCONCLUSIVE", mdata
        assert mdata["with_skill"]["errors"] == 1 and mdata["without_skill"]["errors"] == 1, mdata
        assert isinstance(mdata["cases"][0]["with_skill"]["error"], str) and mdata["cases"][0]["with_skill"]["error"], mdata
        mt = _run_eval(missing_cases, missing_env)
        assert mt.returncode == 0 and "1 err" in mt.stdout, mt.stdout
    print("ok")


if __name__ == "__main__":
    main()
