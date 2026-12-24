#!/usr/bin/env python3
"""Compare zero-skill vs with-skill outcomes (pass rate, tokens, duration) to prune skills empirically.

Usage:
  skill_ab_eval.py cases.json [--rounds N] [--model M] [--effort E] [--json]
                   [--min-token-ratio 1.15]

cases.json:
  [
    {
      "id": "auth-1",
      "skill": "backend-dev",
      "prompt": "Design a minimal password-reset endpoint ...",
      "expect_regex": "rate.?limit|expir",      // optional regex checked on output text
      "check_cmd": "pytest tests/test_reset.py" // optional shell command (exit 0 = pass)
    }
  ]

AODD_AB_CMD overrides the CLI for tests/custom runners; the script appends:
  with_skill:    <prompt>
  without_skill: --disable-slash-commands --setting-sources "" <prompt>
"""
import argparse
import json
import os
import re
import shlex
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_policy  # noqa: E402

EVAL_WORK = "code"


def base_cmd(model=None, effort=None):
    override = os.environ.get("AODD_AB_CMD", "").strip()
    if override:
        return shlex.split(override)
    r = model_policy.resolve("claude", work=EVAL_WORK, model=model, effort=effort)
    if r.get("status") == "vanished":
        raise model_policy.PolicyError(r["message"])
    return ["claude", "-p", "--model", r["model"], "--effort", r["effort"], "--output-format", "json"]


def parse_output(stdout):
    """Extract (text, total_tokens) from Claude JSON output, falling back to plain text."""
    s = (stdout or "").strip()
    if not s:
        return "", 0
    try:
        data = json.loads(s)
    except ValueError:
        return s, 0
    if not isinstance(data, dict):
        return s, 0
    text = str(data.get("result") or data.get("text") or "")
    usage = data.get("usage") if isinstance(data.get("usage"), dict) else {}
    tokens = sum(
        int(usage.get(k) or 0)
        for k in ("input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens")
    )
    if tokens == 0 and isinstance(data.get("tokens"), (int, float)):
        tokens = int(data["tokens"])
    return text, tokens


def judge(case, text, exit_code):
    if exit_code != 0:
        return False
    check_cmd = case.get("check_cmd")
    if check_cmd:
        proc = subprocess.run(check_cmd, shell=True, capture_output=True, text=True, timeout=120)
        if proc.returncode != 0:
            return False
    pat = case.get("expect_regex")
    if pat:
        return re.search(pat, text, re.I | re.S) is not None
    return bool(text.strip())


def run_once(cmd, case, with_skill):
    args = [*cmd]
    if not with_skill:
        args += ["--disable-slash-commands", "--setting-sources", ""]
    args.append(case["prompt"])
    t0 = time.monotonic()
    try:
        proc = subprocess.run(args, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=300)
        rc, out = proc.returncode, proc.stdout
    except (OSError, subprocess.TimeoutExpired) as exc:
        rc, out = 1, str(exc)
    elapsed_ms = int((time.monotonic() - t0) * 1000)
    text, tokens = parse_output(out)
    passed = judge(case, text, rc)
    return {"passed": passed, "tokens": tokens, "elapsed_ms": elapsed_ms}


def verdict(summary, min_token_ratio=1.15):
    w, wo = summary["with_skill"], summary["without_skill"]
    if w["runs"] == 0 or wo["runs"] == 0:
        return "INCONCLUSIVE"
    wp = w["passes"] / w["runs"]
    wop = wo["passes"] / wo["runs"]
    if wp > wop:
        return "KEEP"
    if wp < wop:
        return "PRUNE_CANDIDATE"
    wt = w["tokens"] / w["runs"]
    wot = wo["tokens"] / wo["runs"]
    if wot == 0 or wt >= wot * min_token_ratio:
        return "PRUNE_CANDIDATE"
    return "INCONCLUSIVE"


def evaluate(cases, rounds=1, model=None, effort=None, min_token_ratio=1.15):
    cmd = base_cmd(model=model, effort=effort)
    by_skill = {}
    for case in cases:
        sk = case["skill"]
        entry = by_skill.setdefault(sk, {
            "with_skill": {"passes": 0, "runs": 0, "tokens": 0, "elapsed_ms": 0},
            "without_skill": {"passes": 0, "runs": 0, "tokens": 0, "elapsed_ms": 0},
            "cases": [],
        })
        for _ in range(rounds):
            w = run_once(cmd, case, True)
            wo = run_once(cmd, case, False)
            for key, res in (("with_skill", w), ("without_skill", wo)):
                bucket = entry[key]
                bucket["runs"] += 1
                bucket["passes"] += int(res["passed"])
                bucket["tokens"] += res["tokens"]
                bucket["elapsed_ms"] += res["elapsed_ms"]
            entry["cases"].append({"id": case.get("id", ""), "with_skill": w, "without_skill": wo})
    for sk, entry in by_skill.items():
        entry["verdict"] = verdict(entry, min_token_ratio=min_token_ratio)
    return by_skill


def main():
    ap = argparse.ArgumentParser(description="A/B benchmark zero-skill vs with-skill outcomes.")
    ap.add_argument("cases_file", help="Path to JSON array of A/B cases")
    ap.add_argument("--rounds", type=int, default=1)
    ap.add_argument("--model")
    ap.add_argument("--effort")
    ap.add_argument("--min-token-ratio", type=float, default=1.15)
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    cases = json.loads(Path(args.cases_file).read_text(encoding="utf-8"))
    if not isinstance(cases, list) or not all(isinstance(c, dict) and "skill" in c and "prompt" in c for c in cases):
        sys.exit("cases_file must be a JSON list of objects with 'skill' and 'prompt'")

    results = evaluate(cases, rounds=args.rounds, model=args.model, effort=args.effort, min_token_ratio=args.min_token_ratio)
    if args.json:
        print(json.dumps(results, indent=2, ensure_ascii=False))
        return
    for sk, entry in sorted(results.items()):
        w, wo = entry["with_skill"], entry["without_skill"]
        print(
            f"{sk:24s} | with: {w['passes']}/{w['runs']} ({w['tokens']} tok) "
            f"| without: {wo['passes']}/{wo['runs']} ({wo['tokens']} tok) | {entry['verdict']}"
        )


if __name__ == "__main__":
    main()
