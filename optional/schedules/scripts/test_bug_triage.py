"""Tests for optional/schedules/scripts/bug_triage.py (stdlib only, no network, no real CLIs)."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / "bug_triage.py"


def _git(cwd: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["git", *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        check=True,
    )


def _init_repo(root: Path, with_remote: bool = False) -> Path:
    repo = root / "repo"
    repo.mkdir(parents=True)
    _git(repo, "init", "-b", "main")
    _git(repo, "config", "user.email", "test@example.invalid")
    _git(repo, "config", "user.name", "Test")
    (repo / "app.py").write_text("def add(a, b):\n    return a - b\n", encoding="utf-8")
    (repo / "test_app.py").write_text("import app\nassert app.add(2, 2) == 0\n", encoding="utf-8")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-m", "initial")
    if with_remote:
        bare = root / "origin.git"
        bare.mkdir()
        _git(bare, "init", "--bare")
        _git(repo, "remote", "add", "origin", str(bare))
    return repo


def _make_fake_gh(root: Path, log_file: Path) -> Path:
    gh = root / "fake-gh"
    gh.write_text(
        f"""#!/usr/bin/env python3
import sys
with open({str(log_file)!r}, "a", encoding="utf-8") as f:
    f.write(" ".join(sys.argv[1:]) + "\\n")
if len(sys.argv) >= 3 and sys.argv[1:3] == ["issue", "view"]:
    print("Bug: add(2, 3) returns -1 instead of 5")
elif len(sys.argv) >= 3 and sys.argv[1:3] == ["pr", "create"]:
    print("https://example.invalid/pr/1")
""",
        encoding="utf-8",
    )
    gh.chmod(0o755)
    return gh


def _make_stub_agent(root: Path, mode: str) -> Path:
    stub = root / f"stub-{mode}.py"
    stub.write_text(
        f"""#!/usr/bin/env python3
import os, sys
from pathlib import Path
_ = sys.stdin.read()
stage = os.environ.get("AODD_TRIAGE_STAGE", "")
with open({str(root / "agent.log")!r}, "a", encoding="utf-8") as f:
    f.write(stage + "\\n")
mode = {mode!r}
if stage == "reproduce":
    if mode == "no_red":
        # leaves tests passing
        pass
    else:
        Path("test_app.py").write_text("import app\\nassert app.add(2, 3) == 5\\n", encoding="utf-8")
elif stage == "fix":
    if mode == "oversized":
        Path("app.py").write_text("def add(a, b):\\n    return a + b\\n" + ("# pad\\n" * 40), encoding="utf-8")
    else:
        Path("app.py").write_text("def add(a, b):\\n    return a + b\\n", encoding="utf-8")
    print("Root cause: add() subtracted instead of adding.")
""",
        encoding="utf-8",
    )
    stub.chmod(0o755)
    return stub


def _run_triage(args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess:
    full_env = dict(os.environ)
    full_env.update(env)
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        capture_output=True,
        text=True,
        env=full_env,
    )


def main() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        reports = root / "reports"
        gh_log = root / "gh.log"
        fake_gh = _make_fake_gh(root, gh_log)
        base_env = {"GH_BIN": str(fake_gh), "AODD_HOME": str(root / "aodd"), "AODD_REPORTS": str(reports)}
        report_file = root / "bug-add.md"
        report_file.write_text("add(2, 3) returns -1 instead of 5\n", encoding="utf-8")

        # 1. --dry-run prints plan and writes nothing
        repo1 = _init_repo(root / "c1")
        r = _run_triage(
            ["--repo", str(repo1), "--report-file", str(report_file), "--verify", "python3 -B test_app.py", "--dry-run"],
            base_env,
        )
        assert r.returncode == 0, r.stderr
        assert "dry-run:" in r.stdout and "triage/bug-add" in r.stdout, r.stdout
        assert not reports.exists()

        # 2. Dirty repo refused
        (repo1 / "dirty.txt").write_text("x\n", encoding="utf-8")
        r = _run_triage(
            ["--repo", str(repo1), "--report-file", str(report_file), "--verify", "python3 -B test_app.py"],
            base_env,
        )
        assert r.returncode == 1, (r.returncode, r.stdout, r.stderr)
        assert "uncommitted" in r.stderr, r.stderr

        # 3. RED not reproduced -> Escalation report, worktree/branch cleaned up
        repo2 = _init_repo(root / "c2")
        no_red_stub = _make_stub_agent(root, "no_red")
        r = _run_triage(
            [
                "--repo", str(repo2),
                "--report-file", str(report_file),
                "--verify", "python3 -B test_app.py",
                "--agent-cmd", f"{sys.executable} {no_red_stub}",
                "--reports-dir", str(reports),
            ],
            base_env,
        )
        assert r.returncode == 0, r.stderr
        esc = reports / "triage-bug-add.md"
        assert esc.is_file(), reports
        text = esc.read_text(encoding="utf-8")
        assert "RED not reproduced" in text and "escalated" in text, text
        branches = _git(repo2, "branch").stdout
        assert "triage/bug-add" not in branches, branches

        # 4. Full RED -> GREEN fix + report + draft PR stub call via --issue
        repo3 = _init_repo(root / "c3", with_remote=True)
        fix_stub = _make_stub_agent(root, "fix")
        r = _run_triage(
            [
                "--repo", str(repo3),
                "--issue", "42",
                "--verify", "python3 -B test_app.py",
                "--agent-cmd", f"{sys.executable} {fix_stub}",
                "--open-draft-pr",
                "--reports-dir", str(reports),
            ],
            base_env,
        )
        assert r.returncode == 0, r.stderr
        rep = reports / "triage-issue-42.md"
        assert rep.is_file(), list(reports.iterdir())
        rep_text = rep.read_text(encoding="utf-8")
        assert "Root Cause" in rep_text and "add() subtracted" in rep_text, rep_text
        assert "RED: exit" in rep_text and "GREEN: exit 0" in rep_text, rep_text
        assert "https://example.invalid/pr/1" in rep_text, rep_text
        gh_calls = gh_log.read_text(encoding="utf-8")
        assert "issue view 42" in gh_calls, gh_calls
        assert "pr create --draft --head triage/issue-42" in gh_calls, gh_calls
        # main branch untouched, triage branch kept
        assert "triage/issue-42" in _git(repo3, "branch").stdout
        assert "a - b" in (repo3 / "app.py").read_text(encoding="utf-8")

        # 5. Oversized diff -> Escalation report, NO PR opened
        repo4 = _init_repo(root / "c4", with_remote=True)
        big_stub = _make_stub_agent(root, "oversized")
        big_report = root / "big-bug.md"
        big_report.write_text("big bug\n", encoding="utf-8")
        before_gh = gh_log.read_text(encoding="utf-8")
        r = _run_triage(
            [
                "--repo", str(repo4),
                "--report-file", str(big_report),
                "--verify", "python3 -B test_app.py",
                "--max-diff-lines", "10",
                "--agent-cmd", f"{sys.executable} {big_stub}",
                "--open-draft-pr",
                "--reports-dir", str(reports),
            ],
            base_env,
        )
        assert r.returncode == 0, r.stderr
        big_rep = (reports / "triage-big-bug.md").read_text(encoding="utf-8")
        assert "oversized diff" in big_rep and "no PR opened" in big_rep, big_rep
        assert gh_log.read_text(encoding="utf-8") == before_gh

        # 6. Tests already failing, or verify cannot run -> reported as such, agent never called, no PR
        agent_log = root / "agent.log"
        repo5 = _init_repo(root / "c5", with_remote=True)
        (repo5 / "test_app.py").write_text("raise SystemExit('unrelated failure')\n", encoding="utf-8")
        _git(repo5, "commit", "-am", "break an unrelated test")
        before_agent = agent_log.read_text(encoding="utf-8")
        for name, verify, output in (
            ("broken-suite", "python3 -B test_app.py", "unrelated failure"),
            ("missing-tool", "no-such-test-runner", "no-such-test-runner"),
        ):
            bug = root / f"{name}.md"
            bug.write_text("add(2, 3) returns -1 instead of 5\n", encoding="utf-8")
            r = _run_triage(
                [
                    "--repo", str(repo5),
                    "--report-file", str(bug),
                    "--verify", verify,
                    "--agent-cmd", f"{sys.executable} {fix_stub}",
                    "--open-draft-pr",
                    "--reports-dir", str(reports),
                ],
                base_env,
            )
            assert r.returncode == 0, r.stderr
            text = (reports / f"triage-{name}.md").read_text(encoding="utf-8")
            assert "tests already failing" in text and output in text, text
            assert "RED not reproduced" not in text and "Root Cause" not in text, text
            assert f"triage/{name}" not in _git(repo5, "branch").stdout
        assert agent_log.read_text(encoding="utf-8") == before_agent

        # 7. Without --agent-cmd the default agent command is built from the model policy
        repo6 = _init_repo(root / "c6")
        default_bug = root / "default-agent.md"
        default_bug.write_text("add(2, 3) returns -1 instead of 5\n", encoding="utf-8")
        r = _run_triage(
            [
                "--repo", str(repo6),
                "--report-file", str(default_bug),
                "--verify", "python3 -B test_app.py",
                "--reports-dir", str(reports),
            ],
            {**base_env, "CLAUDE_BIN": str(fix_stub)},
        )
        assert r.returncode == 0, r.stderr
        text = (reports / "triage-default-agent.md").read_text(encoding="utf-8")
        assert "GREEN: exit 0" in text, text
        assert gh_log.read_text(encoding="utf-8") == before_gh

    print("ok")


if __name__ == "__main__":
    main()
