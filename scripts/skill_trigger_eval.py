#!/usr/bin/env python3
"""Measure whether a model opens a model-invoked skill on its own (positive + negative cases).

Only for skills that stay model-invoked (guards like git safety that must fire when nobody asks).
The first answer to an unreliable trigger is to make the skill user-invoked, which removes the need
for this eval; rewriting the description is the fallback for a skill that has to stay model-invoked.

Each case is a request phrased the way a user really types it, never copied from the skill's
description (tuning a description against the same sentences it is tested on overfits: it scores
well on those and still misses new phrasings). Every case runs in a fresh, one-turn session, so no
earlier pick is remembered.

Usage: skill_trigger_eval.py cases.json [--rounds N] [--model M] [--effort E] [--runner claude|agy] [--json] [--baseline prev.json]
cases.json:
  Legacy: {"<skill-name>": ["pos 1", "pos 2", ...], ...}
  Full:   {"<skill-name>": {"positive": [...], "negative": [...]}, ...}
AODD_TRIGGER_CMD overrides the CLI (tests point it at a stub); the prompt is appended as the last argument.
"""
import argparse, json, os, re, shlex, subprocess, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agy_model  # noqa: E402
import model_policy  # noqa: E402

THRESHOLD = 0.5
SKILL_PATH_RE = re.compile(r"skills/([\w.-]+)/SKILL\.md")


EVAL_WORK = "command"  # a one-turn classification run: the cheapest tier at its lowest start effort


def cli(model=None, runner="claude", effort=None):
    """Command line for one run. Without --model/--effort the defaults come from rules/effort/models.json."""
    if os.environ.get("AODD_TRIGGER_CMD"):
        return shlex.split(os.environ["AODD_TRIGGER_CMD"])
    r = model_policy.resolve(runner, work=EVAL_WORK, model=model, effort=effort)
    if r.get("status") == "vanished":  # never fall back to the app's own selection
        raise model_policy.PolicyError(r["message"])
    if runner == "agy":
        m = r["model"]
        cmd = ["agy"]
        if m:
            cmd += ["--model", m]
        return [*cmd, "--mode", "plan", "--dangerously-skip-permissions", "-p"]
    return ["claude", "-p", "--model", r["model"], "--effort", r["effort"], "--output-format", "stream-json", "--verbose", "--max-turns", "1"]


def skills_opened(stream):
    """Skill names the session called through the Skill tool or read via SKILL.md."""
    found = set()
    for line in stream.splitlines():
        try:
            ev = json.loads(line)
        except ValueError:
            found.update(SKILL_PATH_RE.findall(line))
            continue
        if isinstance(ev, dict):
            calls = ev.get("tool_calls")
            if isinstance(calls, list):
                for c in calls:
                    if isinstance(c, dict) and c.get("name") == "Skill":
                        s = (c.get("args") or {}).get("skill")
                        if s:
                            found.add(str(s))
        msg = ev.get("message") if isinstance(ev, dict) else None
        content = msg.get("content") if isinstance(msg, dict) else None  # some events carry a string message
        for item in content if isinstance(content, list) else []:
            if isinstance(item, dict) and item.get("type") == "tool_use":
                if item.get("name") == "Skill":
                    found.add(str((item.get("input") or {}).get("skill", "")))
                else:
                    inp = item.get("input") or {}
                    for k in ("file_path", "path", "Path"):
                        if inp.get(k):
                            found.update(SKILL_PATH_RE.findall(str(inp[k])))
        found.update(SKILL_PATH_RE.findall(line))
    found.discard("")
    return found


def opened(skill, names):
    # Plugin skills come back as "<plugin>:<skill>".
    return any(n == skill or n.endswith(":" + skill) for n in names)


def leaks(skill, prompt):
    return re.search(re.escape(skill), prompt, re.I) is not None


def normalize_case_spec(spec):
    if isinstance(spec, dict):
        return list(spec.get("positive") or []), list(spec.get("negative") or [])
    return list(spec or []), []


def _invoke(cmd, skill, prompt):
    try:
        return subprocess.run([*cmd, prompt], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=300).stdout
    except (OSError, subprocess.TimeoutExpired) as exc:
        print(f"warning: {skill}: {exc}", file=sys.stderr)
        return ""


def run(cases, rounds=1, model=None, runner="claude", effort=None):
    cmd, res = cli(model, runner, effort), {}
    for skill, spec in cases.items():
        pos, neg = normalize_case_spec(spec)
        r = res[skill] = {
            "hits": 0, "runs": 0, "missed": [], "leaked": [p for p in pos if leaks(skill, p)],
            "false_positives": 0, "neg_runs": 0, "false_triggers": [],
        }
        for _ in range(rounds):
            for p in pos:
                r["runs"] += 1
                if opened(skill, skills_opened(_invoke(cmd, skill, p))):
                    r["hits"] += 1
                elif p not in r["missed"]:
                    r["missed"].append(p)
            for p in neg:
                r["neg_runs"] += 1
                if opened(skill, skills_opened(_invoke(cmd, skill, p))):
                    r["false_positives"] += 1
                    if p not in r["false_triggers"]:
                        r["false_triggers"].append(p)
    return res


def compare_baseline(res, baseline):
    """Compare current results against a previous --json output (or bare skill dict)."""
    prev_map = baseline.get("skills", baseline) if isinstance(baseline, dict) else {}
    diffs = {}
    for skill, r in res.items():
        cur_rec = r["hits"] / r["runs"] if r["runs"] else 0.0
        cur_fp = r["false_positives"] / r["neg_runs"] if r["neg_runs"] else 0.0
        p = prev_map.get(skill)
        if not isinstance(p, dict):
            continue
        p_rec = p["hits"] / p["runs"] if p.get("runs") else 0.0
        p_fp = p["false_positives"] / p["neg_runs"] if p.get("neg_runs") else 0.0
        rec_d = round(cur_rec - p_rec, 3)
        fp_d = round(cur_fp - p_fp, 3)
        diffs[skill] = {"recall_delta": rec_d, "fp_delta": fp_d, "regressed": rec_d < 0 or fp_d > 0}
    return diffs


def report(res, baseline=None):
    diffs = compare_baseline(res, baseline) if baseline is not None else {}
    has_neg = any(r.get("neg_runs") for r in res.values())
    hdr = "| Skill | Opened | " + ("False+ | " if has_neg else "") + ("Delta | " if diffs else "") + "Verdict |"
    sep = "|---|---|" + ("---|" if has_neg else "") + ("---|" if diffs else "") + "---|"
    lines = [hdr, sep]
    for skill, r in sorted(res.items()):
        rate = r["hits"] / r["runs"] if r["runs"] else 0
        fp = r.get("false_positives", 0)
        neg_runs = r.get("neg_runs", 0)
        if rate < THRESHOLD:
            verdict = "under half: make it user-invoked, or rewrite the description and re-test on new cases"
        elif neg_runs and fp > 0:
            verdict = "false triggers on negative cases: tighten description boundaries"
        else:
            verdict = "ok"
        cols = [skill, f"{r['hits']}/{r['runs']}"]
        if has_neg:
            cols.append(f"{fp}/{neg_runs}" if neg_runs else "-")
        if diffs:
            d = diffs.get(skill)
            if d:
                cols.append(f"rec {d['recall_delta']:+.2f}, fp {d['fp_delta']:+.2f}" + (" (REGRESSION)" if d["regressed"] else ""))
            else:
                cols.append("new")
        cols.append(verdict)
        lines.append("| " + " | ".join(cols) + " |")
    for skill, r in sorted(res.items()):
        if r["leaked"]:
            lines.append(f"\n{skill}: cases that name the skill do not measure the description: {r['leaked']}")
        if r["missed"]:
            lines.append(f"\n{skill} missed: " + "; ".join(r["missed"]))
        if r.get("false_triggers"):
            lines.append(f"\n{skill} false triggers: " + "; ".join(r["false_triggers"]))
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cases")
    ap.add_argument("--rounds", type=int, default=1)
    ap.add_argument("--model", help="exact model (default: the policy model for the runner)")
    ap.add_argument("--effort", help="effort (default: the policy effort)")
    ap.add_argument("--runner", choices=("claude", "agy"), default="claude")
    ap.add_argument("--json", action="store_true", dest="as_json")
    ap.add_argument("--baseline")
    ap.add_argument("--fail-on-regression", action="store_true")
    a = ap.parse_args()
    try:
        with open(a.cases, encoding="utf-8") as f:
            res = run(json.load(f), a.rounds, a.model, a.runner, a.effort)
    except model_policy.PolicyError as exc:
        print(f"skill_trigger_eval: {exc}", file=sys.stderr)
        return 2
    base = json.load(open(a.baseline, encoding="utf-8")) if a.baseline else None
    diffs = compare_baseline(res, base) if base is not None else {}
    if a.as_json:
        out = {"runner": a.runner, "model": a.model, "rounds": a.rounds, "skills": res}
        if diffs:
            out["baseline_diff"] = diffs
        print(json.dumps(out, indent=2))
    else:
        print(report(res, base))
    if a.fail_on_regression and any(d["regressed"] for d in diffs.values()):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
