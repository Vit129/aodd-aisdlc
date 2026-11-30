#!/usr/bin/env python3
"""Self-test for scripts/fetch-hooks-binary.sh with a stub curl: no network.
Checks the release URL (repo from origin, tag pinned to VERSION), the SHA-256 gate and the fail-open exits.
Run: python3 scripts/test_fetch_hooks_binary.py"""
import hashlib, os, platform, subprocess, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts/fetch-hooks-binary.sh"
ASSETS = {("Darwin", "arm64"): "aodd-hooks-darwin-arm64", ("Darwin", "x86_64"): "aodd-hooks-darwin-x86_64",
          ("Linux", "x86_64"): "aodd-hooks-linux-x86_64"}
ASSET = ASSETS.get((platform.system(), platform.machine()))
STUB = '''#!/usr/bin/env python3
import hashlib, os, sys
args = sys.argv[1:]
out = args[args.index("-o") + 1]
url = next(a for a in args if a.startswith("https://"))
with open(os.environ["STUB_LOG"], "a") as log:
    log.write(url + "\\n")
if os.environ.get("STUB_FAIL"):
    sys.exit(22)
payload = b"#!/bin/sh\\necho stub\\n"
if url.endswith(".sha256"):
    digest = os.environ.get("STUB_BADSUM") and "0" * 64 or hashlib.sha256(payload).hexdigest()
    body = f"{digest}  {url.rsplit('/', 1)[1][:-7]}\\n".encode()
else:
    body = payload
with open(out, "wb") as f:
    f.write(body)
'''

T = Path(tempfile.mkdtemp())
bindir = T / "bin"; bindir.mkdir()
(bindir / "curl").write_text(STUB); (bindir / "curl").chmod(0o755)
checkout = T / "checkout"; checkout.mkdir()
(checkout / "VERSION").write_text("1.2.3\n")
subprocess.run(["git", "init", "-q", str(checkout)], check=True)
subprocess.run(["git", "-C", str(checkout), "remote", "add", "origin", "https://github.com/acme/tools.git"], check=True)


def run(dest, env_extra=None, src=checkout):
    log = T / "urls.log"
    env = {k: v for k, v in os.environ.items() if k not in ("AODD_RELEASE_REPO", "STUB_FAIL", "STUB_BADSUM")}
    env.update(PATH=f"{bindir}{os.pathsep}{os.environ['PATH']}", STUB_LOG=str(log), **(env_extra or {}))
    p = subprocess.run(["bash", str(SCRIPT), str(src), str(dest)], capture_output=True, text=True, env=env)
    urls = log.read_text().split() if log.exists() else []
    if log.exists():
        log.unlink()
    return p, urls


if ASSET is None:  # unsupported machine: the script says so and fails open
    p, _ = run(T / "out/aodd-hooks")
    assert p.returncode == 1 and "no prebuilt aodd-hooks" in p.stderr, p.stderr
    print("ok - unsupported platform fails open")
    raise SystemExit(0)

# 1. URL: repo from origin, tag pinned to VERSION, asset for this machine
dest = T / "out/aodd-hooks"
p, urls = run(dest, {"STUB_FAIL": "1"})
want = f"https://github.com/acme/tools/releases/download/v1.2.3/{ASSET}"
assert p.returncode == 1 and "download failed" in p.stderr and urls[0] == want, (p.stderr, urls)
assert not dest.exists()

# 2. success: checksum matches, binary written and executable
p, urls = run(dest)
assert p.returncode == 0 and dest.is_file() and os.access(dest, os.X_OK), p.stderr
assert dest.read_text().startswith("#!/bin/sh"), dest.read_text()[:40]
assert urls == [want, want + ".sha256"], urls

# 3. checksum mismatch: nothing installed
bad = T / "bad/aodd-hooks"
p, _ = run(bad, {"STUB_BADSUM": "1"})
assert p.returncode == 1 and "checksum mismatch" in p.stderr and not bad.exists(), p.stderr

# 4. AODD_RELEASE_REPO overrides the origin remote
p, urls = run(T / "o2/aodd-hooks", {"STUB_FAIL": "1", "AODD_RELEASE_REPO": "other/fork"})
assert urls[0] == f"https://github.com/other/fork/releases/download/v1.2.3/{ASSET}", urls

# 5. no GitHub origin and no override: fail open with the reason
bare = T / "bare"; bare.mkdir(); (bare / "VERSION").write_text("1.2.3\n")
subprocess.run(["git", "init", "-q", str(bare)], check=True)
p, urls = run(T / "o3/aodd-hooks", src=bare)
assert p.returncode == 1 and "cannot tell the GitHub repo" in p.stderr and not urls, p.stderr
print("ok - fetch-hooks-binary: URL, checksum gate, override, fail-open")
