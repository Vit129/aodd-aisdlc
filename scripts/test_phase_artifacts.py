#!/usr/bin/env python3
"""Prompts keep the canonical plan, mock approval, and HTML validity contract aligned."""
import shlex
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PHASES = ROOT / "skills/ai-sdlc/phases"
workflow = (ROOT / "rules/ai-sdlc-workflow.md").read_text()
interview = (PHASES / "phase1-interview.md").read_text()
design = (PHASES / "phase2-architect-design.md").read_text()
progress = (ROOT / "skills/ai-sdlc/references/ai-sdlc-progress-spec.md").read_text()

for source in (workflow, interview):
    assert "$AODD_PLANS/<slug>/plan-<slug>.md" in source
    assert "plan-<slug>.html" in source
    assert "absolute path" in source and "xdg-open" in source
assert "verify HTML validity" in workflow
assert "explicit mock approval before writing implementation design files" in workflow
assert design.index("## 1. Mock and Gate 1") < design.index("## 2. Implementation design files (after Gate 1)")
assert "$AODD_PLANS/<slug>/mock-<slug>.html" in design and "HTML validity" in design
assert "## Phase status" in progress
for line in ("- [x] interview: /sdlc-interview", "- [x] design: skipped (", "- [ ] quality: /quality", "- [ ] retro: see ## Retro"):
    assert line in progress, line
assert "## Retro" in progress and "Change proposed:" in progress
skill = (ROOT / "skills/ai-sdlc/SKILL.md").read_text()
assert "invoking its standalone skill" in skill and "never silently skipped" in skill and "Next: /<next-skill> <slug>" in skill
assert "## Phase status" in (ROOT / "skills/progress/SKILL.md").read_text()
assert "applicable gates" in (ROOT / "skills/deploy/SKILL.md").read_text()

# Exercise the exact command agents are instructed to run, including paths with spaces.
check = interview.split("```sh\n", 1)[1].split("\n```", 1)[0]
command = shlex.split(check)
assert command[:2] == ["python3", "-c"]
assert "from html.parser import HTMLParser" in command[2]
sample = (
    '<!doctype html><html><head><meta charset="utf-8"><title>Plan</title>'
    '<style>body { color: #123; }</style></head><body><h1>Draft</h1>'
    '<p>Scope and acceptance criteria</p></body></html>'
)

with tempfile.TemporaryDirectory() as folder:
    artifact = Path(folder) / "review me.html"
    for document, valid in (
        (sample, True),
        (sample.replace("<!doctype html>", ""), False),
        ("## Draft\n**Scope**", False),
        (sample.replace("<h1>Draft</h1>", "## Draft\n"), False),
        (sample.replace("Scope and acceptance criteria", "**Scope**"), False),
        (sample.replace('charset="utf-8"', 'charset="iso-8859-1"'), False),
        (sample.removesuffix("</body></html>"), False),
    ):
        artifact.write_text(document, encoding="utf-8")
        result = subprocess.run([*command[:-1], str(artifact)], text=True, capture_output=True)
        assert (result.returncode == 0) == valid, (document, result.stderr)

print("ok - Markdown plan, mock approval, phase status, and HTML checks")
