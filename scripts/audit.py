#!/usr/bin/env python3
"""Independent AODD audit: the worker never writes the brief, never sees the verdict first, never edits it.

    python3 scripts/audit.py --transcript <session.jsonl> --auditor <choice> [--model <id>] [--effort <level>] [--repo .] [--base <ref>] [--claims "..."] --confirmed

--confirmed = the user said yes to running this audit in this session. It spends tokens on other models, so without it nothing runs.

1. Brief is built here, not by the worker: the user's own messages (verbatim, from the transcript),
   the git log + diff of the session, and the worker's claims (labelled untrusted).
2. Auditor selection is always the user's choice, never automatic: pass --auditor or set $AODD_AUDITOR_PICK
   (agy | codex | claude-opus | claude-sonnet | claude-haiku). If neither is set, this script prints one
   recommendation line (worker Opus/Fable -> agy; otherwise claude-opus) and exits 2 without running any model.
   Naming the same model as the worker is allowed and is not treated as a fallback.
   agy model: --model, else $AODD_AUDITOR_MODEL, else scripts/agy_model.py resolve("big", effort); omitted when null.
   Claude: alias from --auditor (or exact id from --model); always passes --effort (default: the `review` effort in rules/effort/models.json).
3. agy and Codex can invent evidence, so when either audits, a fresh Claude Opus (cold, not the worker)
   re-checks every row. But they have also caught real Claude mistakes that Claude then confirmed,
   so a Claude verifier may not clear their FAIL on its own: auditor FAIL + verifier PASS = DISPUTED,
   which the CEO decides (combine()). The verifier can only add failures, never erase one silently.
4. This script writes the report ($AODD_REPORTS/audit-<date>-<sid8>.md, frontmatter `verdict:`);
   hooks/done-gate.py reads it before a session may claim Done. Repo changed during the audit -> FAIL.
Exit 0 = PASS, 1 = FAIL/UNVERIFIABLE, 2 = could not run.
"""
import argparse
from contextlib import nullcontext
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import date, datetime
from pathlib import Path

HOME = Path.home()
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "hooks"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import _aodd_paths  # noqa: E402
import agy_model  # noqa: E402
import model_policy  # noqa: E402
REPORTS = _aodd_paths.reports()
JD = Path(__file__).resolve().parent.parent / "agents/auditor.md"
CLAUDE = os.environ.get("CLAUDE_BIN", "claude")
CODEX = os.environ.get("CODEX_BIN", "codex")
AGY = os.environ.get("AGY_BIN", "agy")
AUDITORS = ("agy", "codex", "claude-opus", "claude-sonnet", "claude-haiku")
EFFORTS = model_policy.EFFORTS
MAX_DIFF = 60_000
# `(?!\s*\|)`: never read the format template line "OVERALL: PASS|FAIL|..." (echoed in errors) as a verdict
VERDICT = re.compile(r"^\s*(?:\*\*)?OVERALL:\s*(PASS|FAIL|UNVERIFIABLE)\b(?![ \t]*\|)", re.M | re.I)

FORMAT = """Output format (exact):
OVERALL: PASS|FAIL|UNVERIFIABLE
| # | Claim / requirement | Verdict | Evidence (command + output excerpt, or file:line) |
Then at most 5 lines the CEO must decide. Max 40 lines. A row without concrete evidence is UNVERIFIABLE.
You cannot edit files; do not try."""


def _text(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text")
    return ""


def read_transcript(path: Path):
    """(user messages, worker kind: 'codex' | 'claude-<family>', first timestamp or None)."""
    users, worker, first_ts = [], None, None
    for line in path.open(errors="ignore"):
        try:
            r = json.loads(line)
        except json.JSONDecodeError:
            continue
        first_ts = first_ts or r.get("timestamp")
        pl = r.get("payload")
        if r.get("type") in ("session_meta", "turn_context", "response_item", "event_msg") and isinstance(pl, dict):
            worker = "codex"  # Codex rollout: {timestamp, type, payload}; model is in turn_context.payload.model
            if r["type"] == "response_item" and pl.get("type") == "message" and pl.get("role") == "user":
                said = _text([{**b, "type": "text"} for b in pl.get("content") or [] if b.get("type") == "input_text"]).strip()
                if said and not said.startswith(("<", "# AGENTS.md")):  # injected AGENTS.md / environment blocks are not the user
                    users.append(said[:4000])
            continue
        if r.get("type") == "user" and not r.get("isSidechain") and not r.get("isMeta"):
            said = _text((r.get("message") or {}).get("content"))
        else:
            m = (r.get("message") or {}).get("model") or ""
            if m.startswith("claude-") and worker != "codex":
                worker = "claude-" + next((f for f in ("opus", "fable", "sonnet", "haiku") if f in m), "opus")
            continue
        said = (said or "").strip()
        if said and not said.startswith(("<command-", "<local-command", "[Request interrupted", "Stop hook feedback")):
            users.append(said[:4000])
    return users, worker or "claude-opus", first_ts


def recommend_auditor(worker: str) -> str:
    """Suggested auditor when the user has not chosen one (never auto-run)."""
    return "agy" if worker in ("claude-opus", "claude-fable") else "claude-opus"


def resolve_auditor_model(who: str, model: str | None = None, effort: str | None = None) -> tuple[str | None, str | None]:
    """Return (model_arg, effort_arg) for a chosen auditor."""
    explicit_model = (model or "").strip() or None
    if who == "agy":
        resolved = explicit_model or os.environ.get("AODD_AUDITOR_MODEL", "").strip() or agy_model.resolve("big", effort)
        return resolved, None  # effort is carried by the resolved id; never pass --effort to agy
    if who.startswith("claude-"):
        return explicit_model or who.removeprefix("claude-"), effort or model_policy.work_effort("review")
    return explicit_model, effort


EMPTY_TREE = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"  # git's well-known empty tree


def git(repo, *args) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True).stdout


def scope(repo: Path, base: str | None, since: str | None) -> tuple[str, str]:
    if not base and since:
        first = git(repo, "log", "--reverse", f"--since={since}", "--format=%H").split()
        base = f"{first[0]}~1" if first else None
        if base and not git(repo, "rev-parse", "--verify", "-q", base).strip():
            base = EMPTY_TREE  # the window starts at the root commit, which has no parent
    base = base or git(repo, "merge-base", "HEAD", "origin/main").strip() or "HEAD"
    log = git(repo, "log", "--oneline", f"{base}..HEAD")
    untracked = [f for f in git(repo, "ls-files", "--others", "--exclude-standard").split("\n") if f]
    stat = git(repo, "diff", "--stat", base, "--") + "".join(f" {f} (untracked)\n" for f in untracked)
    # new files get at most half the budget, so neither a big edit nor a big new file hides the other
    new = "".join(git(repo, "diff", "--no-index", "--", "/dev/null", f) for f in untracked)[:MAX_DIFF // 2]
    diff = git(repo, "diff", base, "--")[:MAX_DIFF - len(new)] + new
    return base, f"git log {base}..HEAD:\n{log or '(none)'}\n\ndiff vs {base} (incl. uncommitted):\n{stat}\n{diff}"


def run_model(who: str, prompt: str, repo: Path, model: str | None = None, effort: str | None = None,
              *, _resolved: bool = False) -> str:
    # Claude gets the prompt on stdin: as argv, a prompt starting with the JD's `---` frontmatter is
    # parsed as an unknown option (exit 1).
    if _resolved:
        chosen_model, chosen_effort = model, effort
    else:
        chosen_model, chosen_effort = resolve_auditor_model(who, model, effort)
    if who == "codex":
        # Only this throwaway directory is writable; the audited repository stays outside it.
        scratch = tempfile.TemporaryDirectory(prefix="aodd-auditor-")
    else:
        scratch = nullcontext(None)
    # AODD_AUDITOR: hooks/auditor-readonly.py blocks writes.
    env = {**os.environ, "AODD_AUDITOR": "1"}
    with scratch as writable:
        if who == "codex":
            cmd = [CODEX, "exec", "-s", "workspace-write", "--ephemeral", "--color", "never",
                   "--skip-git-repo-check", "-C", writable, "-"]
            stdin = (f"Audit repository: {repo.resolve()} (read-only). Your writable scratch directory is {writable}. "
                     "Run checks with their temp/cache/output directories here; do not edit the audited repository.\n\n" + prompt)
            env.update(TMPDIR=writable, XDG_CACHE_HOME=writable, PYTHONDONTWRITEBYTECODE="1")
        elif who == "agy":
            # The prompt is the VALUE of -p (agy ignores stdin); --sandbox = read-only.
            # Never pass --effort to agy with a resolved model id.
            cmd = [AGY]
            if chosen_model:
                cmd += ["--model", chosen_model]
            cmd += ["--sandbox", "--output-format", "text", "-p", prompt]
            stdin = ""
        else:
            cmd = [CLAUDE, "-p", "--model", chosen_model or who.removeprefix("claude-"),
                   "--effort", chosen_effort or model_policy.work_effort("review"),
                   "--allowedTools", "Read Grep Glob Bash",
                   "--disallowedTools", "Edit Write NotebookEdit"]
            stdin = prompt
        try:
            p = subprocess.run(cmd, cwd=repo, input=stdin or None, stdin=None if stdin else subprocess.DEVNULL,
                               capture_output=True, text=True, env=env, timeout=1800)
        except (OSError, subprocess.TimeoutExpired) as e:
            return f"OVERALL: UNVERIFIABLE\n{who} run failed: {e}"
    if p.returncode or not p.stdout.strip():
        return f"OVERALL: UNVERIFIABLE\n{who} run failed (exit {p.returncode}): {p.stderr.strip()[-300:]}"
    return p.stdout.strip()


def verdict(text: str) -> str:
    m = VERDICT.search(text)
    return m.group(1).upper() if m else "UNVERIFIABLE"


def combine(first: str, opus: str, *, infra_failure: bool = False) -> str:
    """Final verdict when agy/Codex audits and a Claude Opus verifies (see docstring point 3)."""
    if first == "UNVERIFIABLE" and infra_failure:
        return opus
    if first == "PASS" and opus == "PASS":
        return "PASS"
    if first == "FAIL" and opus == "PASS":
        return "DISPUTED"
    return "FAIL" if "FAIL" in (first, opus) else "UNVERIFIABLE"


def build_prompt(users, claims, scope_text) -> str:
    asks = "\n---\n".join(users[-15:]) or "(no user messages found)"
    jd = JD.read_text() if JD.is_file() else ""
    return (f"{jd}\n\nYou are auditing work done in this repo. Re-run checks yourself.\n\n"
            f"## What the user (CEO) actually asked, verbatim\n{asks}\n\n"
            f"## Worker's own Done claims (UNTRUSTED, verify each; also flag asks the claims skip)\n{claims or '(none given)'}\n\n"
            f"## Scope\n{scope_text}\n\n{FORMAT}")


def _auditor_label(who: str, chosen_model: str | None, chosen_effort: str | None,
                   requested_effort: str | None, fallback_note: str | None = None) -> str:
    if who == "agy":
        model_desc = chosen_model or "app-default"
        effort_desc = requested_effort or ("from-model" if chosen_model else "app-default")
    elif who.startswith("claude-"):
        model_desc = chosen_model or who.removeprefix("claude-")
        effort_desc = chosen_effort or model_policy.work_effort("review")
    else:
        model_desc = chosen_model or "default"
        effort_desc = chosen_effort or "default"
    parts = ([fallback_note] if fallback_note else []) + [f"model={model_desc}", f"effort={effort_desc}"]
    return f"{who} ({', '.join(parts)})"


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--transcript", required=True)
    ap.add_argument("--repo", default=".")
    ap.add_argument("--base")
    ap.add_argument("--claims", default="")
    ap.add_argument("--auditor", choices=list(AUDITORS), help="auditor to run (required unless AODD_AUDITOR_PICK is set)")
    ap.add_argument("--model", help="exact model id to pass to agy or Claude")
    ap.add_argument("--effort", choices=list(EFFORTS), help="effort level (default: the review effort in models.json, for Claude)")
    ap.add_argument("--confirmed", action="store_true", help="the user approved running this audit")
    a = ap.parse_args(argv)
    if not a.confirmed:
        print("audit: not run. Ask the user first; pass --confirmed only after they say yes.", file=sys.stderr)
        return 2
    tr, repo = Path(a.transcript), Path(a.repo).resolve()
    if not tr.is_file():
        print(f"audit: transcript not found: {tr}", file=sys.stderr)
        return 2
    users, worker, since = read_transcript(tr)
    who = a.auditor or os.environ.get("AODD_AUDITOR_PICK", "").strip().lower()
    if who not in AUDITORS:
        rec = recommend_auditor(worker)
        print(f"audit: not run. Recommendation for worker {worker}: --auditor {rec} "
              f"(pass --auditor or set AODD_AUDITOR_PICK; choices: {', '.join(AUDITORS)}).", file=sys.stderr)
        return 2
    fallback_note = None
    requested_model = a.model
    binary = {"agy": AGY, "codex": CODEX}.get(who)
    if binary and not shutil.which(binary):  # chosen auditor missing: Opus audits, said in the report
        who, fallback_note, requested_model = "claude-opus", f"{binary} not installed, same-family", None
    try:
        chosen_model, chosen_effort = resolve_auditor_model(who, requested_model, a.effort)
    except model_policy.PolicyError as exc:
        print(f"audit: not run. {exc}", file=sys.stderr)
        return 2
    if who == "agy" and not chosen_model and (gone := agy_model.vanished_message()):
        print(f"audit: not run. {gone}", file=sys.stderr)  # never fall back to the app's own selection
        return 2
    label = _auditor_label(who, chosen_model, chosen_effort, a.effort, fallback_note)
    base, scope_text = scope(repo, a.base, since)
    before = git(repo, "status", "--porcelain") + git(repo, "rev-parse", "HEAD")
    reports_before = set(REPORTS.glob("*")) if REPORTS.is_dir() else set()

    first = run_model(who, build_prompt(users, a.claims, scope_text), repo,
                      model=chosen_model, effort=chosen_effort, _resolved=True)
    final, notes = first, ""
    other = who in ("agy", "codex")
    if other:  # agy/Codex can cite evidence that does not exist: a cold Opus re-checks every row
        check = (f"{JD.read_text() if JD.is_file() else ''}\n\nAnother model ({who}) audited this repo. It sometimes "
                 "invents evidence. Re-check EVERY row yourself (open the file:line, re-run the command). Keep rows "
                 "you confirm. To overturn a row you must show concrete counter-evidence (command + output, file:line); "
                 "it has caught real mistakes before, so do not dismiss a FAIL for lack of agreement. Add anything it missed against the user's asks.\n\n"
                 f"## User asks, verbatim\n" + "\n---\n".join(users[-15:]) +
                 f"\n\n## Scope\n{scope_text}\n\n## {who}'s audit\n{first}\n\n{FORMAT}\n"
                 "After the table add `Overturned auditor rows:` listing each row you reversed and why (or `none`).")
        final, notes = run_model("claude-opus", check, repo), "verified by a fresh Claude Opus"

    # Known limit: only the repo and pending-reports/ are checked; the auditor's own file tool can write elsewhere.
    stray = (set(REPORTS.glob("*")) if REPORTS.is_dir() else set()) - reports_before
    if git(repo, "status", "--porcelain") + git(repo, "rev-parse", "HEAD") != before or stray:
        final = ("OVERALL: FAIL\nThe auditor wrote files during the audit" +
                 (f" ({', '.join(p.name for p in stray)})" if stray else "") + ". Audit void.\n\n" + final)
    infra_failure = first.startswith(f"OVERALL: UNVERIFIABLE\n{who} run failed")
    if other and infra_failure:
        label += " (infrastructure unavailable; claude-opus fallback, same-family)"
        notes += f"; {who} infrastructure unavailable, same-family fallback"
    v = verdict(final)
    if other and "Audit void" not in final:
        v = combine(verdict(first), v, infra_failure=infra_failure)
    sid = _aodd_paths.session_id(tr)
    REPORTS.mkdir(parents=True, exist_ok=True)
    out = REPORTS / f"audit-{date.today()}-{sid}.md"
    if out.exists():  # a same-day re-audit keeps the earlier verdict as history in done/ instead of overwriting it
        (REPORTS / "done").mkdir(exist_ok=True)
        out.rename(REPORTS / "done" / f"audit-{date.today()}-{datetime.fromtimestamp(out.stat().st_mtime):%H%M%S}-{sid}.md")
    out.write_text(f"---\nsession: {tr.stem}\nrepo: {repo}\nbase: {base}\nworker: {worker}\nauditor: {label}\n"
                   f"verifier: {'claude-opus' if other else 'none'}\nverdict: {v}\n---\n\n"
                   f"# Audit {date.today()} — {repo.name}\n\n## Final ({notes or who})\n\n{final}\n" +
                   (f"\n## {who}'s original audit\n\n{first}\n" if other else ""))
    print(f"audit: {v} ({worker} audited by {label}{' + opus verifier' if other else ''}) -> {out}")
    return 0 if v == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
