#!/usr/bin/env python3
"""Unit tests for scripts/skill_ab_eval.py using a stub CLI (no network, no real claude)."""
import json
import os
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "skill_ab_eval.py"


def main():
    with tempfile.TemporaryDirectory() as td:
        t = Path(td)
        stub = t / "stub_cli.py"
        stub.write_text(
            "#!/usr/bin/env python3\n"
            "import json, sys\n"
            "args = sys.argv[1:]\n"
            "no_skill = '--disable-slash-commands' in args\n"
            "prompt = args[-1]\n"
            "if 'KEEP_CASE' in prompt:\n"
            "    res = {'result': 'ok rate_limit' if not no_skill else 'missing', 'usage': {'input_tokens': 200 if not no_skill else 100}}\n"
            "else:\n"
            "    res = {'result': 'ok done', 'usage': {'input_tokens': 300 if not no_skill else 150}}\n"
            "print(json.dumps(res))\n",
            encoding="utf-8",
        )
        stub.chmod(stub.stat().st_mode | stat.S_IEXEC)

        cases = t / "cases.json"
        cases.write_text(json.dumps([
            {"id": "k1", "skill": "helpful-skill", "prompt": "KEEP_CASE test", "expect_regex": "rate_limit"},
            {"id": "p1", "skill": "bloat-skill", "prompt": "PRUNE_CASE test", "expect_regex": "done"},
        ]), encoding="utf-8")

        env = {**os.environ, "AODD_AB_CMD": f"{sys.executable} {stub}"}
        proc = subprocess.run([sys.executable, str(SCRIPT), str(cases), "--json"], capture_output=True, text=True, env=env)
        assert proc.returncode == 0, proc.stderr
        data = json.loads(proc.stdout)

        assert data["helpful-skill"]["verdict"] == "KEEP", data["helpful-skill"]
        assert data["helpful-skill"]["with_skill"]["passes"] == 1
        assert data["helpful-skill"]["without_skill"]["passes"] == 0

        assert data["bloat-skill"]["verdict"] == "PRUNE_CANDIDATE", data["bloat-skill"]
        assert data["bloat-skill"]["with_skill"]["passes"] == 1
        assert data["bloat-skill"]["without_skill"]["passes"] == 1
        assert data["bloat-skill"]["with_skill"]["tokens"] == 300
        assert data["bloat-skill"]["without_skill"]["tokens"] == 150

        # Human-readable table mode
        txt = subprocess.run([sys.executable, str(SCRIPT), str(cases)], capture_output=True, text=True, env=env)
        assert txt.returncode == 0 and "KEEP" in txt.stdout and "PRUNE_CANDIDATE" in txt.stdout, txt.stdout
    print("ok")


if __name__ == "__main__":
    main()
