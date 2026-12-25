#!/usr/bin/env python3
"""Every phase can be entered on its own, through /ai-sdlc <phase> or a standalone skill, and they share one
workflow, one progress file, and a complete chain."""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = "rules/ai-sdlc-workflow.md"
PROGRESS = "$AODD_PLANS/<slug>/ai-sdlc-task-progress.md"
REFERENCE = "skills/ai-sdlc/references/phase-skills.md"
PHASES = ("interview", "design", "test-plan", "implement", "quality", "deploy", "progress")   # /ai-sdlc <phase>
STANDALONE = {"sdlc-review": "references/review-coverage.md", "incident": "references/incident-record.md",
              "debug": "references/bug-hunt.md"}
NEXT = {
    "interview": "/ai-sdlc design",
    "design": "/ai-sdlc test-plan",
    "test-plan": "/ai-sdlc implement",
    "implement": "/ai-sdlc quality",
    "quality": "/sdlc-review",
    "sdlc-review": "none",
    "deploy": "delivery-workflow",
    "incident": "none",
    "debug": "/ai-sdlc implement",
    "progress": "from progress",
}

workflow = (ROOT / WORKFLOW).read_text()
assert "Reviewer: `rules/coding/review-report.md` on the Phase 4 diff after Phase 5 verification passes." in workflow, (
    "The workflow must place diff review after Phase 5 verification."
)

entries = (ROOT / REFERENCE).read_text()
table = {}
for line in entries.splitlines():
    cells = [cell.strip() for cell in line.strip("|").split("|")]
    if len(cells) == 5 and cells[0].startswith("`"):
        name = cells[0].strip("`")
        assert name not in table, f"duplicate table row: {name}"
        table[name] = cells[1:]
assert table.keys() == NEXT.keys(), "the entries table must list exactly the ten entries"
assert WORKFLOW in entries and "takes precedence" in entries and PROGRESS in entries

skill = (ROOT / "skills/ai-sdlc/SKILL.md").read_text()
argument = next(line for line in skill.splitlines() if line.startswith("- Arguments:"))
for name, following in NEXT.items():
    assert table[name][-1].strip("`") == following, name
    source = table[name][0].strip("`")
    assert (ROOT / source).is_file() or (ROOT / "skills/ai-sdlc" / source).is_file(), (name, source)
    if name in PHASES:
        assert f"`{name}`" in argument, f"/ai-sdlc does not accept the phase {name}"
        assert not (ROOT / "skills" / name).exists(), f"{name} is an entry of ai-sdlc, not a second skill"
    else:
        body = (ROOT / "skills" / name / "SKILL.md").read_text()
        assert f"name: {name}\n" in body and len(body.splitlines()) < 60, name
        assert WORKFLOW in body and "takes precedence" in body, name
        assert PROGRESS in body and REFERENCE in body, name
        assert STANDALONE[name] in body and STANDALONE[name] == source, name
        assert (f"Next: {following} <slug>" if following != "none" else "No next skill") in body, name


def section(title):
    return entries.split(f"## {title}\n")[1].split("\n## ")[0]


# the approval stops and prerequisites of each phase
per_phase = {m[1]: m[2] for m in re.finditer(r"^- \*\*(.+?):\*\* (.+)$", section("Per phase"), re.M)}
assert per_phase.keys() == {"Interview", "Design", "Test plan", "Implement", "Quality"}
assert "stop at Gate 1" in per_phase["Design"] and "until the user approves" in per_phase["Design"]
assert "stop at Gate 2" in per_phase["Test plan"] and "Ready for coding" in per_phase["Test plan"]
assert "RED" in per_phase["Implement"] and "incident" in per_phase["Implement"]
assert "Gates 1–2 and Ready for coding" in table["implement"][1] and "Gate 1" in table["test-plan"][1]
assert all(text in section("Deploy") for text in ("quality", "evidence", "sdlc-review", "🔴 High", "stop", "delivery-workflow"))
assert "Read-only" in section("Progress") and "incident" in section("Progress")
review = (ROOT / "skills/sdlc-review/SKILL.md").read_text()
assert "read-only" in review and "Coverage" in review and "No next skill" in review

for entry, expected in (
    ("interview", ["design", "test-plan", "implement", "quality", "sdlc-review"]),
    ("debug", ["implement", "quality", "sdlc-review"]),
):
    current = entry
    for following in expected:
        current = table[current][-1].strip("`").split()[-1].lstrip("/")
        assert current == following, f"broken chain from {entry}"
    assert table[current][-1] == "none"

print("ok - phase entries share the workflow and progress file")
