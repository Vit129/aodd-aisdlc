#!/usr/bin/env python3
"""skill_trigger_eval: counts positive hits, negative false positives, agy/claude parsing, and baseline diffs."""
import importlib.util, json, os, pathlib, subprocess, sys, tempfile
from unittest.mock import patch

here = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("ste", here / "skill_trigger_eval.py")
ste = importlib.util.module_from_spec(spec); spec.loader.exec_module(ste)

with tempfile.TemporaryDirectory() as d:
    d = pathlib.Path(d)
    # Stub CLI: opens git-safety when prompt says "branch", or reads SKILL.md path when prompt says "wrong".
    stub = d / "stub.py"
    stub.write_text(
        "import json,sys\np=sys.argv[-1]\n"
        "if 'branch' in p:\n"
        "  print(json.dumps({'type':'assistant','message':{'content':[{'type':'tool_use','name':'Skill','input':{'skill':'git-safety'}}]}}))\n"
        "if 'wrong' in p:\n"
        "  print('read skills/git-safety/SKILL.md')\n"
        "print(json.dumps({'type':'result','result':'done'}))\n")
    os.environ["AODD_TRIGGER_CMD"] = f"{sys.executable} {stub}"

    assert ste.skills_opened('{"type":"system","message":"plain string"}\n') == set()
    assert ste.skills_opened('{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"a:b"}}]}}\nnot json\n') == {"a:b"}
    assert ste.skills_opened('{"tool_calls":[{"name":"Skill","args":{"skill":"debug"}}]}\n') == {"debug"}
    assert ste.skills_opened('loading ~/.claude/skills/incident/SKILL.md now\n') == {"incident"}

    cases = d / "cases.json"
    cases.write_text(json.dumps({"git-safety": ["delete the old branch", "is this merged yet", "clean up feature work", "remove branch x"]}))
    res = ste.run(json.loads(cases.read_text()), rounds=1)
    assert res["git-safety"]["hits"] == 2 and res["git-safety"]["runs"] == 4, res
    out = ste.report(res)
    assert "git-safety" in out and "2/4" in out and "make it user-invoked" not in out, out

    res2 = ste.run({"git-safety": ["is this merged yet", "clean up feature work", "x"]}, rounds=2)
    assert res2["git-safety"]["hits"] == 0 and res2["git-safety"]["runs"] == 6
    assert "make it user-invoked" in ste.report(res2)

    # Positive + negative cases and baseline diff regression detection.
    neg_cases = d / "neg_cases.json"
    neg_cases.write_text(json.dumps({
        "git-safety": {
            "positive": ["delete the old branch", "remove branch x"],
            "negative": ["explain how git rebase works", "wrong branch guess"],
        }
    }))
    res_neg = ste.run(json.loads(neg_cases.read_text()), rounds=1)
    assert res_neg["git-safety"]["hits"] == 2 and res_neg["git-safety"]["false_positives"] == 1, res_neg
    neg_out = ste.report(res_neg)
    assert "False+" in neg_out and "1/2" in neg_out and "false triggers" in neg_out, neg_out

    base = d / "base.json"
    base.write_text(json.dumps({"skills": {"git-safety": {"hits": 2, "runs": 2, "false_positives": 0, "neg_runs": 2}}}))
    diff = ste.compare_baseline(res_neg, json.loads(base.read_text()))
    assert diff["git-safety"]["regressed"] and diff["git-safety"]["fp_delta"] == 0.5, diff
    assert "REGRESSION" in ste.report(res_neg, json.loads(base.read_text()))

    # CLI --json + --fail-on-regression
    p = subprocess.run(
        [sys.executable, str(here / "skill_trigger_eval.py"), str(neg_cases), "--json", "--baseline", str(base), "--fail-on-regression"],
        capture_output=True, text=True,
    )
    assert p.returncode == 1, p.stderr
    parsed = json.loads(p.stdout)
    assert parsed["baseline_diff"]["git-safety"]["regressed"] is True

    # defaults come from rules/effort/models.json (work "command": small tier, low effort)
    os.environ.pop("AODD_TRIGGER_CMD", None)
    cc = ste.cli()
    assert cc[cc.index("--model") + 1] == "haiku" and cc[cc.index("--effort") + 1] == "low"
    cc = ste.cli("custom-model", "claude", "high")  # explicit values win, each independently
    assert cc[cc.index("--model") + 1] == "custom-model" and cc[cc.index("--effort") + 1] == "high"
    cc = ste.cli(None, "claude", "high")
    assert cc[cc.index("--model") + 1] == "haiku" and cc[cc.index("--effort") + 1] == "high"
    # agy runner resolves the small tier through agy_model and omits --model when null
    fake = {"tool": "agy", "model": "resolved-small-low", "effort": "low"}
    with patch.object(ste.model_policy, "resolve", return_value=fake) as res_mock:
        c = ste.cli(None, "agy")
    assert res_mock.call_args.kwargs["work"] == "command"
    assert c[:3] == ["agy", "--model", "resolved-small-low"] and "--effort" not in c
    with patch.object(ste.model_policy, "resolve", return_value={**fake, "model": None}):
        c_none = ste.cli(None, "agy")
    assert c_none[0] == "agy" and "--model" not in c_none and "--effort" not in c_none

    # A case that contains the skill's own name is a leaked exam question.
    assert ste.leaks("git-safety", "use git-safety here") and not ste.leaks("git-safety", "is it merged")
print("ok - skill_trigger_eval")
