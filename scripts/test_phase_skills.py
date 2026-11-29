#!/usr/bin/env python3
"""Standalone entries share one workflow, one progress file, and a complete phase chain."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = "rules/ai-sdlc-workflow.md"
PROGRESS = "$AODD_PLANS/<slug>/ai-sdlc-task-progress.md"
REFERENCE = "skills/ai-sdlc/references/phase-skills.md"
NEXT = {
    "sdlc-interview": "design",
    "design": "test-plan",
    "test-plan": "implement",
    "implement": "quality",
    "quality": "sdlc-review",
    "sdlc-review": None,
    "deploy": "delivery-workflow",
    "incident": None,
    "debug": "implement",
    "progress": "from progress",
}
SOURCE = {
    "sdlc-interview": "phases/phase1-interview.md",
    "design": "phases/phase2-architect-design.md",
    "test-plan": "phases/phase3-test-plan.md",
    "implement": "phases/phase4-dev-implement.md",
    "quality": "phases/phase5-qa-verify.md",
    "sdlc-review": "references/review-coverage.md",
    "deploy": "skills/delivery-workflow/SKILL.md",
    "incident": "references/incident-record.md",
    "debug": "references/bug-hunt.md",
    "progress": "references/ai-sdlc-progress-spec.md",
}

workflow = (ROOT / WORKFLOW).read_text()
assert "Reviewer: `rules/coding/review-report.md` on the Phase 4 diff after Phase 5 verification passes." in workflow, (
    "The workflow must place diff review after Phase 5 verification."
)

table = {}
for line in (ROOT / REFERENCE).read_text().splitlines():
    cells = [cell.strip() for cell in line.strip("|").split("|")]
    if len(cells) == 6 and cells[0].startswith("`"):
        name = cells[0].strip("`")
        assert name not in table, f"duplicate table row: {name}"
        table[name] = cells[1:]
assert table.keys() == NEXT.keys(), "phase-skills table must list exactly the ten entries"

for name, next_skill in NEXT.items():
    body = (ROOT / "skills" / name / "SKILL.md").read_text()
    assert f"name: {name}\n" in body and len(body.splitlines()) < 60, name
    assert WORKFLOW in body and "takes precedence" in body, name
    assert PROGRESS in body and REFERENCE in body, name
    assert SOURCE[name] in body and SOURCE[name] in table[name][0], name
    assert table[name][-1].strip("`") == (next_skill or "none"), name
    if name in {"sdlc-interview", "design", "test-plan", "implement", "quality", "debug"}:
        assert f"Next: /{next_skill} <slug>" in body, name
    elif next_skill is None:
        assert "No next skill" in body, name

deploy = (ROOT / "skills/deploy/SKILL.md").read_text()
assert all(text in deploy for text in ("quality", "evidence", "sdlc-review", "severe", "stop", "delivery-workflow"))
review = (ROOT / "skills/sdlc-review/SKILL.md").read_text()
assert "read-only" in review and "Coverage" in review and "No next skill" in review

for entry, expected in (
    ("sdlc-interview", ["design", "test-plan", "implement", "quality", "sdlc-review"]),
    ("debug", ["implement", "quality", "sdlc-review"]),
):
    current = entry
    for following in expected:
        current = table[current][-1].strip("`")
        assert current == following, f"broken chain from {entry}"
    assert table[current][-1] == "none"

print("ok - standalone phase skills share the workflow and progress file")
