#!/usr/bin/env python3
"""Self-test for scripts/upload-hooks-binary.sh with stub uname, cargo and gh: no build, no network.
Run: python3 scripts/test_upload_hooks_binary.py"""
import os, shutil, subprocess, tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "upload-hooks-binary.sh"
T = Path(tempfile.mkdtemp()).resolve()
bindir = T / "bin"; bindir.mkdir()
home = T / "home"; home.mkdir()
repo = T / "repo"; (repo / "scripts").mkdir(parents=True)
STUBS = {
    "uname": 'case "$1" in -s) echo "${STUB_OS:-Darwin}" ;; -m) echo arm64 ;; esac',
    "cargo": 'echo "$RUSTFLAGS" >> "$STUB_LOG"\nwhile [ "$1" != --target-dir ]; do shift; done\n'
             'd="$2/aarch64-apple-darwin/release"; mkdir -p "$d"\nprintf \'#!/bin/sh\\n# %s\\n\' "$STUB_LEAK" > "$d/aodd-hooks"; chmod +x "$d/aodd-hooks"',
    "gh": 'echo "gh $*" >> "$STUB_LOG"\nshasum -a 256 -c aodd-hooks-darwin-arm64.sha256 >> "$STUB_LOG"',
}
for name, body in STUBS.items():
    (bindir / name).write_text(f"#!/bin/sh\n{body}\n"); (bindir / name).chmod(0o755)
shutil.copy(SCRIPT, repo / "scripts/upload-hooks-binary.sh")
ENV = {**os.environ, "PATH": f"{bindir}{os.pathsep}{os.environ['PATH']}", "HOME": str(home), "STUB_LOG": str(T / "log"),
       "STUB_LEAK": "clean", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}


def git(*args):
    subprocess.run(["git", "-C", str(repo), "-c", "user.name=Test", "-c", "user.email=test@example.invalid", *args], check=True, capture_output=True, env=ENV)


def run(**extra):
    (T / "log").write_text("")
    p = subprocess.run(["bash", str(repo / "scripts/upload-hooks-binary.sh"), "v1.0.0"], capture_output=True, text=True, env={**ENV, **extra})
    return p.returncode, p.stderr, (T / "log").read_text()


git("init", "-b", "main"); git("remote", "add", "origin", "https://github.com/acme/tools.git")
git("add", "scripts/upload-hooks-binary.sh"); git("commit", "-m", "one"); git("tag", "v1.0.0")

rc, err, log = run()
assert rc == 0, err
assert "gh release upload v1.0.0 aodd-hooks-darwin-arm64 aodd-hooks-darwin-arm64.sha256 --clobber" in log and "acme/tools" in log, log
assert "aodd-hooks-darwin-arm64: OK" in log and f"--remap-path-prefix={home}=" in log, log

rc, err, log = run(STUB_LEAK=f"{home}/src/lib.rs")
assert rc == 1 and "not uploaded" in err and "gh " not in log, (err, log)

rc, err, log = run(STUB_OS="Linux")
assert rc == 1 and "Apple Silicon" in err and not log, (err, log)

(repo / "stray").write_text("x")
rc, err, log = run()
assert rc == 1 and "clean" in err and not log, (err, log)

git("add", "stray"); git("commit", "-m", "two")
rc, err, log = run()
assert rc == 1 and "check out v1.0.0" in err and not log, (err, log)
print("ok - upload-hooks-binary: assets, checksum, path leak, platform, clean tree, tag")
