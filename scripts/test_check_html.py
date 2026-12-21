#!/usr/bin/env python3
"""scripts/check_html.py accepts a complete self-contained HTML document and rejects the rest."""
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check_html.py"
sample = (
    '<!doctype html><html><head><meta charset="utf-8"><title>Plan</title>'
    '<style>body { color: #123; }</style></head><body><h1>Draft</h1>'
    '<p>Scope and acceptance criteria</p></body></html>'
)


def run(*args):
    return subprocess.run([sys.executable, str(SCRIPT), *args], text=True, capture_output=True)


with tempfile.TemporaryDirectory() as folder:
    artifact = Path(folder) / "review me.html"  # a path with spaces
    for document, valid in (
        (sample, True),
        (sample.replace("<!doctype html>", ""), False),
        ("## Draft\n**Scope**", False),
        (sample.replace("<h1>Draft</h1>", "## Draft\n"), False),
        (sample.replace("Scope and acceptance criteria", "**Scope**"), False),
        (sample.replace('charset="utf-8"', 'charset="iso-8859-1"'), False),
        (sample.removesuffix("</body></html>"), False),
        # Markdown characters inside pre/code are content, not leftovers.
        (sample.replace("<p>Scope and acceptance criteria</p>",
                        "<pre>## Heading\n**bold**</pre><code>**x**</code>"), True),
    ):
        artifact.write_text(document, encoding="utf-8")
        result = run(str(artifact))
        assert (result.returncode == 0) == valid, (document, result.stderr)
        assert "Traceback" not in result.stderr, result.stderr

    # Missing argument: short usage, non-zero, no traceback.
    result = run()
    assert result.returncode != 0 and "usage" in result.stderr.lower(), result.stderr
    assert "Traceback" not in result.stderr, result.stderr

    # Missing file: short error, non-zero, no traceback.
    result = run(str(Path(folder) / "absent.html"))
    assert result.returncode != 0 and result.stderr.strip(), result.stderr
    assert "Traceback" not in result.stderr, result.stderr

print("ok - HTML validity checker")
