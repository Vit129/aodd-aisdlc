#!/usr/bin/env python3
"""Check that an HTML file is a complete, self-contained document without leftover Markdown.

Usage: python3 scripts/check_html.py <absolute path to the .html file>
Exit 0 when valid; otherwise a short message on stderr and a non-zero exit.
"""
from html.parser import HTMLParser
from pathlib import Path
import re
import sys


class Document(HTMLParser):
    def __init__(self):
        super().__init__()
        self.starts = set()
        self.ends = set()
        self.utf8 = False
        self.raw = 0  # depth inside pre/code/script/style, where # and ** are content

    def handle_starttag(self, tag, attrs):
        self.starts.add(tag)
        self.raw += tag in ("pre", "code", "script", "style")
        if tag == "meta" and (dict(attrs).get("charset") or "").lower() == "utf-8":
            self.utf8 = True

    def handle_endtag(self, tag):
        self.ends.add(tag)
        self.raw -= tag in ("pre", "code", "script", "style") and self.raw > 0

    def handle_data(self, data):
        if not self.raw and re.search(r"(?m)^\s*#{1,6}\s|\*\*", data):
            sys.exit("Remove leftover Markdown headings or emphasis")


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
    parts = {"html", "head", "body"}
    if not source.lstrip("\ufeff \t\r\n").lower().startswith("<!doctype html>") or not (
        parts <= doc.starts and parts <= doc.ends and doc.utf8
    ):
        sys.exit("Expected a complete HTML document with a doctype and UTF-8 metadata")


if __name__ == "__main__":
    main(sys.argv)
