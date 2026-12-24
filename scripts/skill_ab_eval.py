#!/usr/bin/env python3
"""Compare zero-skill vs with-skill outcomes (pass rate, tokens, duration) to prune skills empirically.

Usage:
  skill_ab_eval.py cases.json [--rounds N] [--model M] [--effort E] [--json]
                   [--min-token-ratio 1.15] [--check-timeout SECONDS]

cases.json:
  [
    {
      "id": "auth-1",
      "skill": "backend-dev",
      "prompt": "Design a minimal password-reset endpoint ...",
      "expect_regex": "rate.?limit|expir",      // optional regex checked on output text
      "check_cmd": "pytest tests/test_reset.py", // optional shell command (exit 0 = pass)
      "workdir": "fixtures/auth"                 // optional path relative to cases.json, copied into temp cwd
    }
  ]

Skills marked disable-model-invocation are never opened by the model, so they come out INCONCLUSIVE.

AODD_AB_CMD overrides the CLI for tests/custom runners; the script appends:
  with_skill:    [--permission-mode acceptEdits] <prompt>
  without_skill: [--permission-mode acceptEdits] --settings '{"skillOverrides":{"<skill>":"off"}}' <prompt>
(--permission-mode acceptEdits is added only when the case has check_cmd.)
"""
import argparse
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_policy  # noqa: E402
from skill_trigger_eval import opened, skills_opened  # noqa: E402

EVAL_WORK = "code"
CHECK_TIMEOUT = 120


def base_cmd(model=None, effort=None):
    override = os.environ.get("AODD_AB_CMD", "").strip()
    if override:
        return shlex.split(override)
    r = model_policy.resolve("claude", work=EVAL_WORK, model=model, effort=effort)
    if r.get("status") == "vanished":
        raise model_policy.PolicyError(r["message"])
    return [
        "claude", "-p", "--model", r["model"], "--effort", r["effort"],
        "--output-format", "stream-json", "--verbose",
    ]


def _extract_result(data):
    text = str(data.get("result") or data.get("text") or "")
    usage = data.get("usage") if isinstance(data.get("usage"), dict) else {}
    tokens = sum(
        int(usage.get(k) or 0)
        for k in ("input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens")
    )
    if tokens == 0 and isinstance(data.get("tokens"), (int, float)):
        tokens = int(data["tokens"])
    return text, tokens


def parse_output(stdout):
    """Extract (text, total_tokens) from stream-json, single JSON, or plain text."""
    s = (stdout or "").strip()
    if not s:
        return "", 0
    result_ev = None
    for line in s.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if isinstance(ev, dict) and ev.get("type") == "result":
            result_ev = ev
    if result_ev is not None:
        return _extract_result(result_ev)
    try:
        data = json.loads(s)
    except ValueError:
        return s, 0
    if not isinstance(data, dict):
        return s, 0
    return _extract_result(data)


def judge(case, text, exit_code, cwd=None, check_timeout=CHECK_TIMEOUT):
    if exit_code != 0:
        return False
    check_cmd = case.get("check_cmd")
    if check_cmd:
        try:
            proc = subprocess.run(check_cmd, shell=True, capture_output=True, text=True, cwd=cwd, timeout=check_timeout)
        except subprocess.TimeoutExpired:
            return False
        if proc.returncode != 0:
            return False
    pat = case.get("expect_regex")
    if pat:
        return re.search(pat, text, re.I | re.S) is not None
    return bool(text.strip())


def run_once(cmd, case, with_skill, cases_dir=None, check_timeout=CHECK_TIMEOUT):
    args = [*cmd]
    if case.get("check_cmd"):
        args += ["--permission-mode", "acceptEdits"]
    if not with_skill:
        override = json.dumps({"skillOverrides": {case["skill"]: "off"}}, separators=(",", ":"))
        args += ["--settings", override]
    args.append(case["prompt"])

    with tempfile.TemporaryDirectory() as cwd:
        if case.get("workdir"):
            if cases_dir is None:
                return {
                    "passed": False, "tokens": 0, "elapsed_ms": 0,
                    "skill_opened": False, "error": "cases_dir required for workdir",
                }
            src_dir = (Path(cases_dir) / case["workdir"]).resolve()
            if not src_dir.is_dir():
                return {
                    "passed": False, "tokens": 0, "elapsed_ms": 0,
                    "skill_opened": False, "error": f"workdir not found: {case['workdir']}",
                }
            shutil.copytree(src_dir, cwd, dirs_exist_ok=True)

        t0 = time.monotonic()
        error = None
        try:
            proc = subprocess.run(args, capture_output=True, text=True, stdin=subprocess.DEVNULL, cwd=cwd, timeout=300)
            rc, out = proc.returncode, proc.stdout
            if rc != 0:
                stderr = (proc.stderr or "").strip()
                error = f"exit {rc}: {stderr}" if stderr else f"exit {rc}"
        except (OSError, subprocess.TimeoutExpired) as exc:
            rc, out, error = 1, "", str(exc)
        elapsed_ms = int((time.monotonic() - t0) * 1000)

        text, tokens = parse_output(out)
        skill_opened = opened(case["skill"], skills_opened(out)) if out else False
        passed = judge(case, text, rc, cwd=cwd, check_timeout=check_timeout) if error is None else False
    return {
        "passed": passed,
        "tokens": tokens,
        "elapsed_ms": elapsed_ms,
        "skill_opened": skill_opened,
        "error": error,
    }


def verdict(summary, min_token_ratio=1.15):
    w, wo = summary["with_skill"], summary["without_skill"]
    if w["runs"] == 0 or wo["runs"] == 0:
        return "INCONCLUSIVE", "no runs"
    if w.get("errors", 0) > 0 or wo.get("errors", 0) > 0:
        return "INCONCLUSIVE", "execution error"
    if w["passes"] == 0 and wo["passes"] == 0:
        return "INCONCLUSIVE", "both sides passed 0 runs"
    if not any(c["with_skill"].get("skill_opened") for c in summary.get("cases", [])):
        return "INCONCLUSIVE", "skill never opened"
    wp = w["passes"] / w["runs"]
    wop = wo["passes"] / wo["runs"]
    if wp > wop:
        return "KEEP", "higher pass rate with skill"
    if wp < wop:
        return "PRUNE_CANDIDATE", "lower pass rate with skill"
    if w["tokens"] == 0 or wo["tokens"] == 0:
        return "INCONCLUSIVE", "missing token data"
    wt = w["tokens"] / w["runs"]
    wot = wo["tokens"] / wo["runs"]
    if wt >= wot * min_token_ratio:
        return "PRUNE_CANDIDATE", "equal pass rate with more tokens"
    return "INCONCLUSIVE", "equal pass rate and similar tokens"


def evaluate(cases, rounds=1, model=None, effort=None, min_token_ratio=1.15, cases_dir=None, check_timeout=CHECK_TIMEOUT):
    cmd = base_cmd(model=model, effort=effort)
    by_skill = {}
    for case in cases:
        sk = case["skill"]
        entry = by_skill.setdefault(sk, {
            "with_skill": {"passes": 0, "runs": 0, "tokens": 0, "elapsed_ms": 0, "errors": 0},
            "without_skill": {"passes": 0, "runs": 0, "tokens": 0, "elapsed_ms": 0, "errors": 0},
            "cases": [],
        })
        for _ in range(rounds):
            w = run_once(cmd, case, True, cases_dir=cases_dir, check_timeout=check_timeout)
            wo = run_once(cmd, case, False, cases_dir=cases_dir, check_timeout=check_timeout)
            for key, res in (("with_skill", w), ("without_skill", wo)):
                bucket = entry[key]
                bucket["runs"] += 1
                bucket["passes"] += int(res["passed"])
                bucket["tokens"] += res["tokens"]
                bucket["elapsed_ms"] += res["elapsed_ms"]
                bucket["errors"] += int(res["error"] is not None)
            entry["cases"].append({"id": case.get("id", ""), "with_skill": w, "without_skill": wo})
    for sk, entry in by_skill.items():
        entry["verdict"], entry["reason"] = verdict(entry, min_token_ratio=min_token_ratio)
    return by_skill


def main():
    ap = argparse.ArgumentParser(description="A/B benchmark zero-skill vs with-skill outcomes.")
    ap.add_argument("cases_file", help="Path to JSON array of A/B cases")
    ap.add_argument("--rounds", type=int, default=1)
    ap.add_argument("--model")
    ap.add_argument("--effort")
    ap.add_argument("--min-token-ratio", type=float, default=1.15)
    ap.add_argument("--check-timeout", type=float, default=CHECK_TIMEOUT)
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    cases_path = Path(args.cases_file).resolve()
    cases = json.loads(cases_path.read_text(encoding="utf-8"))
    if not isinstance(cases, list) or not all(isinstance(c, dict) and "skill" in c and "prompt" in c for c in cases):
        sys.exit("cases_file must be a JSON list of objects with 'skill' and 'prompt'")

    results = evaluate(
        cases,
        rounds=args.rounds,
        model=args.model,
        effort=args.effort,
        min_token_ratio=args.min_token_ratio,
        cases_dir=cases_path.parent,
        check_timeout=args.check_timeout,
    )
    if args.json:
        print(json.dumps(results, indent=2, ensure_ascii=False))
        return
    for sk, entry in sorted(results.items()):
        w, wo = entry["with_skill"], entry["without_skill"]
        print(
            f"{sk:24s} | with: {w['passes']}/{w['runs']} ({w['tokens']} tok, {w['errors']} err) "
            f"| without: {wo['passes']}/{wo['runs']} ({wo['tokens']} tok, {wo['errors']} err) "
            f"| {entry['verdict']} ({entry['reason']})"
        )


if __name__ == "__main__":
    main()
