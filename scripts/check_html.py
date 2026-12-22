#!/usr/bin/env python3
"""Check that an HTML file is a complete, self-contained document without leftover Markdown.

Usage: python3 scripts/check_html.py <absolute path to the .html file>
Exit 0 when valid; otherwise a short message on stderr and a non-zero exit.
"""
from html.parser import HTMLParser
from pathlib import Path
import re
import sys


RAW = ("pre", "code", "script", "style")  # # and * inside these are content
BLOCK = frozenset(
    "address article aside blockquote body caption dd details dialog div dl dt fieldset figcaption figure "
    "footer form h1 h2 h3 h4 h5 h6 head header hr html li main menu nav ol option p pre section summary "
    "table tbody td tfoot th thead title tr ul".split()
)
# Only ASCII letters, digits and _ glue a marker to a word: Thai or Japanese text has no spaces around emphasis.
# An emphasis never crosses a blank line, which is what separates two blocks in the collected text.
MARKDOWN = re.compile(
    r"(?m)^[^\S\n]*#{1,6}[^\S\n]+\S"  # heading
    r"|(?<![A-Za-z0-9_*])\*{2,3}(?=[^\s*])"  # ** opening a word, paired or not
    r"|(?<![A-Za-z0-9_*])(\*{1,3})(?=[^\s*])(?:(?!\n[^\S\n]*\n)[^*])*?(?<=[^\s*])\1(?![A-Za-z0-9_*])"
    r"|(?<![A-Za-z0-9_])(_{1,3})(?=[^\s_])(?:(?!\n[^\S\n]*\n)(?:[^_]|(?<=\w)_(?=\w)))*?(?<=[^\s_])\2(?![A-Za-z0-9_])"
)


class Document(HTMLParser):
    def __init__(self):
        super().__init__()
        self.starts = set()
        self.ends = set()
        self.utf8 = False
        self.raw = 0  # depth inside the RAW tags
        self.in_style = False
        self.text = []
        self.css = []
        self.external = False

    def handle_starttag(self, tag, attrs):
        self.starts.add(tag)
        values = {name: (value or "").strip().lower() for name, value in attrs}
        if tag == "meta" and values.get("charset") == "utf-8":
            self.utf8 = True
        asset = None
        if tag == "script":
            asset = values.get("src")
        elif tag == "link" and "stylesheet" in values.get("rel", "").split():
            asset = values.get("href")
        if asset is not None and not asset.startswith("data:"):
            self.external = True
        self.in_style |= tag == "style"
        if tag in BLOCK:
            self.text.append("\n\n")
        elif tag == "br":
            self.text.append("\n")
        if tag in RAW:
            if not self.raw:
                self.text.append("\0")  # stands for the content: neither a space nor part of a word
            self.raw += 1

    def handle_endtag(self, tag):
        self.ends.add(tag)
        if tag == "style":
            self.in_style = False
        if tag in RAW and self.raw:
            self.raw -= 1
        if tag in BLOCK:
            self.text.append("\n\n")

    def handle_data(self, data):
        if self.in_style:
            self.css.append(data)
        if not self.raw:
            self.text.append(data)


def external_css(css):
    """True when an @import or @font-face loads something that is not a data: URL."""
    css = re.sub(r"/\*.*?\*/", " ", css, flags=re.S)
    urls = re.findall(r"""(?i)@import\s*(?:url\(\s*)?["']?\s*([^"'\s);]*)""", css)
    for block in re.findall(r"(?i)@font-face\s*\{([^}]*)\}", css):
        urls += re.findall(r"""(?i)url\(\s*["']?\s*([^"'\s)]*)""", block)
    return any(not url.lower().startswith("data:") for url in urls)


def main(argv):
    if len(argv) != 2:
        sys.exit("usage: python3 scripts/check_html.py <absolute path to the .html file>")
    try:
        source = Path(argv[1]).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        sys.exit(f"Cannot read {argv[1]}: {error}")
    doc = Document()
    doc.feed(source)
    doc.close()
    if doc.external or external_css("\n".join(doc.css)):
        sys.exit("Remove external assets: inline the scripts, stylesheets and fonts")
    if MARKDOWN.search("".join(doc.text)):
        sys.exit("Remove leftover Markdown headings or emphasis")
    parts = {"html", "head", "body"}
    if not source.lstrip("\ufeff \t\r\n").lower().startswith("<!doctype html>") or not (
        parts <= doc.starts and parts <= doc.ends and doc.utf8
    ):
        sys.exit("Expected a complete HTML document with a doctype and UTF-8 metadata")


if __name__ == "__main__":
    main(sys.argv)
