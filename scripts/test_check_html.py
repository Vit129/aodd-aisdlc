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


P = "Scope and acceptance criteria"
STYLE = "body { color: #123; }"


def text(body):  # the sample with its paragraph replaced
    return sample.replace(f"<p>{P}</p>", body)


def head(extra):  # the sample with markup added to <head>
    return sample.replace("</head>", extra + "</head>")


def css(rule):
    return sample.replace(STYLE, rule)


external = [head(x) for x in (
    '<script src="https://example.com/a.js"></script>',
    '<script SRC="app.js"></script>',
    '<link rel="stylesheet" href="https://example.com/a.css">',
    '<link href="a.css" rel="alternate STYLESHEET">',
)] + [css(x) for x in (
    '@import "https://example.com/a.css";',
    "@IMPORT url(a.css);",
    "@import/**/'a.css';",
    "@font-face { font-family: a; src: url(https://example.com/a.woff2); }",
    '@font-face { font-family: a; src: url(data:font/woff2;base64,AA==), URL( "a.woff" ); }',
)]
inline = [head(x) for x in (
    '<script src="data:text/javascript,1"></script>',
    '<script>const a = 1;</script>',
    '<link rel="stylesheet" href="data:text/css,p{}">',
    '<link rel="icon" href="https://example.com/a.ico">',
)] + [css(x) for x in (
    '@import url("data:text/css,p{}");',
    '@font-face { font-family: a; src: local(a), url("data:font/woff2;base64,AA=="); }',
    "/* @import url(a.css); */",
    "body { background: url(a.png); }",
    "/* *note* and ## more */\n## x {}",
)] + [text('<a href="https://example.com/">x</a><img src="a.png">')]

emphasis = [text(f"<p>{x}</p>") for x in (
    "*x*", "**x**", "__x__", "_x_", "***x***", "(*two words*).", "**Scope", "**a <i>b</i> c**",
    "a <b>*</b>x* b", "**<code>make</code>**", "_see snake_case_",
    "\u0e04\u0e33**\u0e2b\u0e19\u0e32**\u0e04\u0e33",  # no spaces between words, as in Thai
    "*wrapped\nline*",
    "\u0e04\u0e33**\u0e2b", "\u0e04\u0e33*\u0e2b*\u0e04\u0e33", "\u0e04\u0e33_\u0e2b_\u0e04\u0e33",
)] + [text(x) for x in ("## <code>x</code>", "<p>a<br>## b</p>", "<ul><li># one</li></ul>", "<div>intro<p>## b</p></div>")]
plain = [text(f"<p>{x}</p>") for x in (
    "snake_case_name", "2 ** 3", "2 * 3 * 4", "5*3*2", "x**2", "*.py and *.md", "a * b", "_private and more_fields",
    "<b>Issue</b> # 5", "<code>x</code> # 5", "#5", "<span>C</span># is fine",
)] + [text(x) for x in (
    "<table><tr><th>#</th><th>a</th></tr></table>",
    "<ul><li>a *</li><li>b* c</li></ul>",
    "<p>note *</p><p>see* below</p>",
    "<script>// **x** *y*\n## z</script>",
)]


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
        # Each required tag on its own.
        *((sample.replace(tag, ""), False) for tag in ("<html>", "<head>", "<body>", "</head>", "</body>", "</html>")),
        (sample.replace("<title>Plan", "<title>**Plan**"), False),
        *((document, False) for document in external + emphasis),
        *((document, True) for document in inline + plain),
    ):
        artifact.write_text(document, encoding="utf-8")
        result = run(str(artifact))
        assert (result.returncode == 0) == valid, (document, result.stderr)
        assert "Traceback" not in result.stderr, result.stderr

    # Bytes that are not UTF-8 are rejected, not replaced.
    artifact.write_bytes(sample.encode().replace(b"Scope", b"Sc\xffpe"))
    result = run(str(artifact))
    assert result.returncode != 0 and "Traceback" not in result.stderr, result.stderr

    # Missing argument: short usage, non-zero, no traceback.
    result = run()
    assert result.returncode != 0 and "usage" in result.stderr.lower(), result.stderr
    assert "Traceback" not in result.stderr, result.stderr

    # Missing file: short error, non-zero, no traceback.
    result = run(str(Path(folder) / "absent.html"))
    assert result.returncode != 0 and result.stderr.strip(), result.stderr
    assert "Traceback" not in result.stderr, result.stderr

print("ok - HTML validity checker")
