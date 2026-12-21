#!/usr/bin/env python3
"""Prompts keep the canonical plan, mock approval, and HTML validity contract aligned."""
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

# The HTML check lives in scripts/check_html.py (cases: scripts/test_check_html.py).
assert 'python3 scripts/check_html.py "/absolute/path/to/artifact.html"' in interview
assert (ROOT / "scripts/check_html.py").is_file()

print("ok - Markdown plan, mock approval, phase status, and HTML checks")
