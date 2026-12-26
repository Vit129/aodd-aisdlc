#!/usr/bin/env python3
"""Automated bug triage in an isolated git worktree:
  1. Gather bug text (--issue via `gh issue view` or --report-file) + optional vault notes.
  2. Baseline: require --verify to exit 0 on the untouched code, so a later RED can only come from the repro test.
  3. Reproduce (RED): ask agent for a minimal failing test; require --verify to exit non-zero.
  4. Fix (GREEN): ask agent for a minimal root-cause fix; require --verify to exit 0.
  5. Diff guard: count added+deleted lines against base; escalate if > --max-diff-lines.
  6. Delivery: write report to $AODD_REPORTS/triage-<slug>.md; open a draft PR only with --open-draft-pr.

Safety invariants: refuses a dirty repo, works in a dedicated worktree on `triage/<slug>`,
never commits to `main`/`master`, never auto-merges, never bypasses `--verify`.
"""
import argparse
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOGICAL_HERE = Path(os.path.abspath(__file__)).parent
for _d in (LOGICAL_HERE.parent / "hooks", HERE.parent / "hooks", HERE.parents[2] / "hooks"):
    if (_d / "_aodd_paths.py").is_file():
        sys.path.append(str(_d))
        break
import _aodd_paths as paths  # noqa: E402

for _d in (HERE, HERE.parents[2] / "scripts"):
    if (_d / "model_policy.py").is_file():
        sys.path.append(str(_d))
        break
import model_policy  # noqa: E402

AGENT_TIMEOUT = 900
VERIFY_TIMEOUT = 300


def _slugify(raw: str) -> str:
    s = re.sub(r"[^a-zA-Z0-9]+", "-", raw.strip().lower()).strip("-")
    return (s[:48] or "bug").strip("-")


def _run(cmd, cwd=None, input_text=None, timeout=VERIFY_TIMEOUT, shell=False):
    return subprocess.run(
        cmd,
        cwd=cwd,
        input=input_text,
        capture_output=True,
        text=True,
        timeout=timeout,
        shell=shell,
    )


def _gh_bin() -> str:
    return os.environ.get("GH_BIN") or shutil.which("gh") or "gh"


def _detect_verify(repo: Path) -> str | None:
    if (repo / "Cargo.toml").is_file():
        return "cargo test"
    if (repo / "package.json").is_file():
        return "npm test"
    if (repo / "go.mod").is_file():
        return "go test ./..."
    if (repo / "pyproject.toml").is_file() or (repo / "pytest.ini").is_file():
        return "pytest"
    if (repo / "Makefile").is_file():
        return "make test"
    return None


def _default_agent_argv() -> list[str]:
    exe = os.environ.get("CLAUDE_BIN") or shutil.which("claude") or "claude"
    pick = model_policy.resolve("claude", work="implement")
    return [exe, "-p", "--model", pick["model"], "--effort", pick["effort"]]


def _gather_bug_text(repo: Path, issue: str | None, report_file: str | None) -> tuple[str, str]:
    if report_file:
        p = Path(report_file)
        text = p.read_text(encoding="utf-8", errors="replace").strip()
        return _slugify(p.stem), text
    r = _run([_gh_bin(), "issue", "view", str(issue)], cwd=repo, timeout=60)
    if r.returncode != 0:
        raise RuntimeError(f"gh issue view {issue} failed (exit {r.returncode}): {r.stderr.strip()[:300]}")
    return _slugify(f"issue-{issue}"), r.stdout.strip()


def _vault_notes_hint(repo: Path, bug_text: str) -> str:
    """Best-effort, fail-open lookup in local vault notes if aodd-hooks is available."""
    hooks_bin = shutil.which("aodd-hooks")
    if not hooks_bin:
        return ""
    query = " ".join(bug_text.split()[:12])
    if not query:
        return ""
    try:
        r = _run([hooks_bin, "memory", "notes", "find", '{"cwd": "%s", "query": "%s", "limit": 3}' % (str(repo).replace('"', '\\"'), query.replace('"', '\\"'))], timeout=15)
        if r.returncode == 0 and r.stdout.strip():
            return r.stdout.strip()[:1200]
    except Exception:
        pass
    return ""


def _diff_stats(worktree: Path, base_sha: str) -> tuple[int, str]:
    r = _run(["git", "diff", "--numstat", base_sha], cwd=worktree, timeout=60)
    total = 0
    lines = []
    for line in r.stdout.splitlines():
        parts = line.split("\t", 2)
        if len(parts) != 3:
            continue
        add_s, del_s, path = parts
        added = int(add_s) if add_s.isdigit() else 0
        deleted = int(del_s) if del_s.isdigit() else 0
        total += added + deleted
        lines.append(f"- `{path}` (+{added} / -{deleted})")
    return total, "\n".join(lines) if lines else "- (no diff)"


def _write_report(reports_dir: Path, slug: str, title: str, sections: list[tuple[str, str]]) -> Path:
    reports_dir.mkdir(parents=True, exist_ok=True)
    out = reports_dir / f"triage-{slug}.md"
    parts = [f"# {title}\n"]
    for heading, body in sections:
        parts.append(f"## {heading}\n\n{body.strip()}\n")
    out.write_text("\n".join(parts), encoding="utf-8")
    return out


def _cleanup_worktree(repo: Path, wt: Path, branch: str, keep_branch: bool) -> None:
    if wt.exists():
        _run(["git", "worktree", "remove", "--force", str(wt)], cwd=repo, timeout=60)
    if wt.exists():
        shutil.rmtree(wt, ignore_errors=True)
    if not keep_branch:
        _run(["git", "branch", "-D", branch], cwd=repo, timeout=30)


def _invoke_agent(agent_cmd: str | None, prompt: str, cwd: Path, stage: str) -> subprocess.CompletedProcess:
    env = dict(os.environ)
    env["AODD_TRIAGE_STAGE"] = stage
    if agent_cmd:
        return subprocess.run(
            agent_cmd,
            cwd=cwd,
            input=prompt,
            capture_output=True,
            text=True,
            timeout=AGENT_TIMEOUT,
            shell=True,
            env=env,
        )
    argv = _default_agent_argv()
    return subprocess.run(
        argv,
        cwd=cwd,
        input=prompt,
        capture_output=True,
        text=True,
        timeout=AGENT_TIMEOUT,
        shell=False,
        env=env,
    )


def _run_verify(verify_cmd: str, cwd: Path) -> subprocess.CompletedProcess:
    return _run(verify_cmd, cwd=cwd, timeout=VERIFY_TIMEOUT, shell=True)


def triage(args: argparse.Namespace) -> int:
    repo = Path(args.repo).expanduser().resolve()
    if not (repo / ".git").exists():
        print(f"error: not a git repository: {repo}", file=sys.stderr)
        return 1

    # Refuse dirty repo.
    status = _run(["git", "status", "--porcelain"], cwd=repo, timeout=30)
    if status.returncode != 0:
        print(f"error: git status failed: {status.stderr.strip()}", file=sys.stderr)
        return 1
    if status.stdout.strip():
        print(f"error: repository has uncommitted changes; refusing to run triage in {repo}", file=sys.stderr)
        return 1

    verify_cmd = args.verify or _detect_verify(repo)
    if not verify_cmd:
        print("error: could not auto-detect verify command; pass --verify <cmd>", file=sys.stderr)
        return 1

    try:
        slug, bug_text = _gather_bug_text(repo, args.issue, args.report_file)
    except (OSError, RuntimeError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1

    branch = f"triage/{slug}"
    if branch in ("main", "master"):
        print(f"error: refusing to use protected branch {branch}", file=sys.stderr)
        return 1

    reports_dir = Path(args.reports_dir).expanduser() if args.reports_dir else paths.reports()

    if args.dry_run:
        print(
            f"dry-run: repo={repo} branch={branch} verify={shlex.quote(verify_cmd)} "
            f"max_diff_lines={args.max_diff_lines} open_draft_pr={args.open_draft_pr} "
            f"reports_dir={reports_dir}"
        )
        return 0

    base_sha_r = _run(["git", "rev-parse", "HEAD"], cwd=repo, timeout=30)
    if base_sha_r.returncode != 0:
        print(f"error: git rev-parse HEAD failed: {base_sha_r.stderr.strip()}", file=sys.stderr)
        return 1
    base_sha = base_sha_r.stdout.strip()

    vault_hint = _vault_notes_hint(repo, bug_text)
    wt_root = Path(tempfile.mkdtemp(prefix=f"aodd-triage-{slug}-"))
    wt = wt_root / "wt"
    keep_branch = False
    try:
        add_wt = _run(["git", "worktree", "add", "-b", branch, str(wt), base_sha], cwd=repo, timeout=60)
        if add_wt.returncode != 0:
            print(f"error: git worktree add failed: {add_wt.stderr.strip()}", file=sys.stderr)
            return 1

        # Stage 2: Baseline. A suite that already fails would make any repro test look like RED.
        baseline = _run_verify(verify_cmd, wt)
        if baseline.returncode != 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (tests already failing)",
                [
                    ("Status", f"escalated — verify exited {baseline.returncode} before any change; the reported bug was not triaged"),
                    ("Bug Report", bug_text),
                    ("Verification Command", f"`{verify_cmd}` (exit {baseline.returncode} on untouched {base_sha[:12]})"),
                    ("Output", (baseline.stdout + "\n" + baseline.stderr).strip()[-1500:] or "(empty)"),
                    ("Next Step", "Fix the existing failure or the test setup first, or pass a narrower `--verify` that passes on the current code."),
                ],
            )
            return 0

        # Stage 3: Reproduce (RED)
        repro_prompt = (
            "Stage: REPRODUCE (RED).\n"
            "Add ONE minimal failing test that reproduces the bug below. Do NOT fix the bug yet.\n\n"
            f"Bug report:\n{bug_text}\n"
        )
        if vault_hint:
            repro_prompt += f"\nRelated vault notes:\n{vault_hint}\n"
        repro_agent = _invoke_agent(args.agent_cmd, repro_prompt, wt, stage="reproduce")
        if repro_agent.returncode != 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (reproduce agent failed)",
                [
                    ("Status", "escalated — reproduce stage agent exited non-zero"),
                    ("Bug Report", bug_text),
                    ("Agent Output", (repro_agent.stderr or repro_agent.stdout).strip()[:1000] or "(empty)"),
                ],
            )
            return 0

        red = _run_verify(verify_cmd, wt)
        if red.returncode == 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (RED not reproduced)",
                [
                    ("Status", "escalated — bug was not reproduced (verify exited 0 during RED stage)"),
                    ("Bug Report", bug_text),
                    ("Verification Command", f"`{verify_cmd}` exited 0"),
                    ("Output", (red.stdout + "\n" + red.stderr).strip()[:1500] or "(empty)"),
                ],
            )
            return 0

        # Stage 4: Fix (GREEN)
        fix_prompt = (
            "Stage: FIX (GREEN).\n"
            "Apply the minimal root-cause fix (Simplicity First, no speculative defensive code). "
            "Do not remove or weaken the failing test.\n\n"
            f"Bug report:\n{bug_text}\n\n"
            f"Failing verification output (`{verify_cmd}`, exit {red.returncode}):\n"
            f"{(red.stdout + red.stderr).strip()[:2000]}\n"
        )
        fix_agent = _invoke_agent(args.agent_cmd, fix_prompt, wt, stage="fix")
        if fix_agent.returncode != 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (fix agent failed)",
                [
                    ("Status", "escalated — fix stage agent exited non-zero"),
                    ("Bug Report", bug_text),
                    ("Agent Output", (fix_agent.stderr or fix_agent.stdout).strip()[:1000] or "(empty)"),
                ],
            )
            return 0

        green = _run_verify(verify_cmd, wt)
        if green.returncode != 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (fix failed verification)",
                [
                    ("Status", f"escalated — verify exited {green.returncode} after fix"),
                    ("Bug Report", bug_text),
                    ("Verification Command", f"`{verify_cmd}` (exit {green.returncode})"),
                    ("Output", (green.stdout + "\n" + green.stderr).strip()[:1500] or "(empty)"),
                ],
            )
            return 0

        # Stage 5: Diff guard
        _run(["git", "add", "-A"], cwd=wt, timeout=30)
        total_lines, diff_stat = _diff_stats(wt, base_sha)
        if total_lines > args.max_diff_lines:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (oversized diff)",
                [
                    ("Status", f"escalated — diff has {total_lines} changed lines (limit {args.max_diff_lines}); no PR opened"),
                    ("Bug Report", bug_text),
                    ("Diff Stat", diff_stat),
                    ("Verification", f"`{verify_cmd}` passed (exit 0), but diff exceeded `--max-diff-lines`."),
                ],
            )
            return 0

        # Commit verified fix on triage/<slug> inside the worktree
        commit_r = _run(["git", "commit", "-m", f"fix: triage {slug}"], cwd=wt, timeout=30)
        if commit_r.returncode != 0:
            _write_report(
                reports_dir,
                slug,
                f"Escalation Report: {slug} (commit failed)",
                [
                    ("Status", "escalated — verified fix could not be committed"),
                    ("Git Output", (commit_r.stderr or commit_r.stdout).strip()[:1000]),
                ],
            )
            return 0
        keep_branch = True

        pr_status = "not opened (`--open-draft-pr` not set)"
        if args.open_draft_pr:
            push_r = _run(["git", "push", "-u", "origin", branch], cwd=wt, timeout=120)
            if push_r.returncode != 0:
                pr_status = f"push failed (exit {push_r.returncode}): {push_r.stderr.strip()[:300]}"
            else:
                pr_body = f"Automated bug triage for `{slug}`.\n\nVerified with `{verify_cmd}` (exit 0).\nTotal changed lines: {total_lines}."
                pr_r = _run(
                    [_gh_bin(), "pr", "create", "--draft", "--head", branch, "--title", f"fix: {slug}", "--body", pr_body],
                    cwd=wt,
                    timeout=60,
                )
                if pr_r.returncode == 0:
                    pr_status = pr_r.stdout.strip() or "draft PR created"
                else:
                    pr_status = f"draft PR creation failed (exit {pr_r.returncode}): {pr_r.stderr.strip()[:300]}"

        root_cause = (fix_agent.stdout or "").strip() or "(see commit diff)"
        _write_report(
            reports_dir,
            slug,
            f"Triage Report: {slug}",
            [
                ("Root Cause", root_cause),
                ("Repro", f"Branch `{branch}` reproduced the bug (RED exit {red.returncode})."),
                ("Verification", f"Command: `{verify_cmd}`\n- Baseline: exit 0\n- RED: exit {red.returncode}\n- GREEN: exit {green.returncode}"),
                ("Diff Stat", f"Total changed lines: {total_lines} (limit {args.max_diff_lines})\n\n{diff_stat}"),
                ("Draft PR", pr_status),
                (
                    "Reviewer Checklist",
                    "- [ ] Root cause matches the minimal diff\n"
                    "- [ ] Regression test fails without the fix and passes with it\n"
                    "- [ ] No unrelated edits or speculative code",
                ),
            ],
        )
        return 0
    finally:
        _cleanup_worktree(repo, wt, branch, keep_branch=keep_branch)
        shutil.rmtree(wt_root, ignore_errors=True)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="Automated bug triage in an isolated git worktree.")
    ap.add_argument("--repo", required=True, help="Path to clean git repository")
    src = ap.add_mutually_exclusive_group(required=True)
    src.add_argument("--issue", help="GitHub issue number (fetched via gh issue view)")
    src.add_argument("--report-file", help="Path to a bug report markdown/text file")
    ap.add_argument("--verify", help="Verification command (auto-detected if omitted)")
    ap.add_argument("--max-diff-lines", type=int, default=300, help="Max allowed added+deleted lines (default 300)")
    ap.add_argument("--agent-cmd", help="Override agent command (receives prompt on stdin)")
    ap.add_argument("--open-draft-pr", action="store_true", help="Push branch and open a draft PR if all gates pass")
    ap.add_argument("--dry-run", action="store_true", help="Show plan without creating a worktree or calling the agent")
    ap.add_argument("--reports-dir", help="Override reports directory (default: $AODD_REPORTS)")
    args = ap.parse_args(argv)
    return triage(args)


if __name__ == "__main__":
    sys.exit(main())
