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
for line in ("- [x] interview: /ai-sdlc interview", "- [x] design: skipped (", "- [ ] quality: /ai-sdlc quality", "- [ ] retro: see ## Retro"):
    assert line in progress, line
assert "## Retro" in progress and "Change proposed:" in progress
skill = (ROOT / "skills/ai-sdlc/SKILL.md").read_text()
assert "naming it in the reply" in skill and "never silently skipped" in skill and "Next: /ai-sdlc <phase> <slug>" in skill
entries = (ROOT / "skills/ai-sdlc/references/phase-skills.md").read_text()
assert "## Phase status" in entries.split("## Progress")[1] and "applicable gates" in entries.split("## Deploy")[1]

# After the gates: one approval, no more questions, then a PR and a preview the user can open.
LONG_RUN = "skills/ai-sdlc/references/long-run.md"
long_run = (ROOT / LONG_RUN).read_text()
for heading in ("## One stop or two", "## What the approval covers", "## The run", "## Hand over: a PR and a running preview"):
    assert heading in long_run, heading
assert "**Documents, in the same PR:**" in long_run and "no change: <why>" in long_run
assert "preview choice" in long_run and "§ Stages" in long_run
stages = (ROOT / "skills/delivery-workflow/SKILL.md").read_text().split("## Stages")[1].split("## Version contract")[0]
for choice in ("preview", "production", "commit-push-merge", "release", "deploy", "full-cycle"):
    assert f"`{choice}`" in stages, choice
assert "It never covers merge, release, deploy" in long_run and "Draft PR" in long_run and "127.0.0.1" in long_run
for path in ("rules/ai-sdlc-workflow.md", "skills/ai-sdlc/SKILL.md", "skills/ai-sdlc/phases/phase2-architect-design.md",
             "skills/ai-sdlc/phases/phase3-test-plan.md", "skills/ai-sdlc/phases/phase5-qa-verify.md"):
    assert "references/long-run.md" in (ROOT / path).read_text(), path

# The HTML check lives in scripts/check_html.py (cases: scripts/test_check_html.py).
assert 'python3 scripts/check_html.py "/absolute/path/to/artifact.html"' in interview
assert (ROOT / "scripts/check_html.py").is_file()

print("ok - Markdown plan, mock approval, phase status, and HTML checks")
