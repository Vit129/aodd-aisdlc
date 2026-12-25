#!/usr/bin/env python3
"""A changed rule leaves its old wording behind in files nobody re-read. Every rule change that drops a
term, tool, gate or path adds the old wording here in the same PR, so this check lists each leftover as
file:line. `ban_only` terms may still appear in a line that forbids them (never, no, not, avoid, ...)."""
import re, sys
from rulescan import text_units

# (regex, why it is retired, ban_only)
RETIRED = [
    (r"\bGate 3\b|\b(?:three|3) (?:approval )?gates\b|\bGates 1.3\b", "the workflow has 2 gates", False),
    (r"\bHAR\b|\.har\b|routeFromHAR|recordHar", "QA mocks come from playwright-cli, not HAR files", False),
    (r"\bpostman\b", "Postman migration was removed", False),
    (r"networkidle", "wait for a specific response or a web-first assertion", True),
    (r"waitForTimeout", "hard waits are forbidden (rules/playwright/pw-coding-standards.md)", True),
    (r"\bRobot Framework\b|robotframework|rules/robot/|\.robot\b|accessibility_id|\bAppium\b",
     "mobile tests use Mobilewright (rules/playwright/mobile.md)", False),
    (r"getByTestId\(['\"][a-z]+-[a-z-]+['\"]\)|data-testid=\"[a-z]+-[a-z-]+\"",
     "testids are {type}_{contextElement}_{page} (rules/data-testid-mapping.md)", False),
    (r"agent-memory/plans", "plans live under $AODD_PLANS", False),
    (r"\b(?:android|ios)_automation\b", "mobile tests use unified mobile_automation (Mobilewright)", False),
    (r"\bResources Discovery\b", "use Existing Asset Scan (phase2-existing-asset-scan.md)", False),
    (r"\bthree approvals\b", "the workflow has 2 approval gates", False),
    (r"\bskill-capture-nudge\b", "skill-capture-nudge was retired (features close with ## Retro)", False),
    (r"\bCONTEXT\.md\b|\bCONTEXT-MAP\.md\b",
     "CONTEXT.md was retired; fold terms into PRODUCT.md, DESIGN.md, and ARCHITECTURE.md", False),
    (r"`?rg`? \+ `?Read`? is the primary method", "code search order: graph first for structure, rg for exact text and as fallback (rules/coding.md § 3)", False),
    (r"\bgemini-prompting\.md\b",
     "gemini-prompting.md was retired; universal guardrails live in rules/ai-sdlc-workflow.md and rules/ai-sdlc/delegation.md", False),
    (r"Changes after Gate 2|changes-after-gate-2", "changes are logged from Gate 1 (ai-sdlc-progress-spec.md)", False),
    (r"no open 🔴 High finding", "delivery blocks open High and Med (rules/coding/review-report.md)", False),
    (r"fk_\{table\}_\{ref_table\}", "foreign keys are fk_{table}_{column} (skills/ai-sdlc/references/api-contract.md)", False),
    (r"\b(?:backend-dev|frontend-dev|uxui-designer)\b", "retired: see api-contract.md, ui-check.md (skills/ai-sdlc/references/) and the sdlc-review checklists", False),
    (r"skills/playwright-cli\b", "the tool ships its own skill (rules/playwright/cli-session.md)", False),
    (r"/sdlc-interview\b|`sdlc-interview`|`/(?:design|test-plan|implement|quality|deploy|progress)\b|Next: /(?:design|test-plan|implement|quality)\b|skills/(?:sdlc-interview|design|test-plan|implement|quality|deploy|progress)\b",
     "phases are entries of one skill: /ai-sdlc <phase> <slug>", False),
    (r"exempting cosmetic fixes only|every fix gets an incident record",
     "record only when criteria hold (skills/ai-sdlc/references/incident-record.md § When to record)", False),
]
BAN = re.compile(r"\b(?:never|no|not|don't|do not|avoid|forbidden|instead of|replace[sd]?|without|zero)\b|❌|🚩", re.I)

hits = []
for rx, why, ban_only in RETIRED:
    pat = re.compile(rx, re.I if "postman" in rx else 0)
    for rel, ln, line in text_units():
        if (m := pat.search(line)) and not (ban_only and BAN.search(line)):
            hits.append(f"{rel}:{ln}: {m.group(0)!r} ({why})")
if hits:
    sys.exit(f"{len(hits)} retired term(s) still in use:\n  " + "\n  ".join(hits))
print("ok - no retired term outside a prohibition")
