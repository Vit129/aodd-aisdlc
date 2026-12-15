# Robot Framework Workflow

Write → Review → Execute → Heal. The full mobile test automation cycle.

## 1. Code Writer

Generate Robot Framework + Appium test files from architecture design.

**Input:** Architecture Design + Test Structure Blueprint from `$AODD_PLANS/<slug>/<slug>-architecture.md`.

**Steps:**
1. Read coding rules from `rules/robot/` (rf-coding-standards.md + android.md or ios.md) — ALL parts
2. Read architecture and test structure blueprint
3. Create directory structure (mkdir -p) — folders kebab-case
4. Generate YAML fixtures — `fixtures/[platform]/sit.yaml` (and other envs) with environment-specific data and TH/EN UI labels, per `rules/robot/rf-coding-standards.md` § Folder Structure
5. Generate page objects (.robot) — Library imports, locators (accessibility_id priority), Keywords with Thai JSDoc
6. Generate test robot files — AAA pattern, mandatory tags, [TC-xxxx] prefix, Setup/Teardown using DbService
7. Integrate Expert Gems: Hybrid API Setup, Self-Healing, Deep Linking

**Naming:** Folders kebab-case, files lowerCamelCase (.robot) or snake_case (.py)

**Folder Structure:**
```
tests/mobile-testing/
├── tests-mobile/[platform]/[SYSTEM_KEBAB]/[SYSTEM_FEATURE_KEBAB]/[systemFeature].robot
├── pages/[platform]/[SYSTEM_KEBAB]/[SYSTEM_FEATURE_KEBAB]/[systemFeature]Page.robot
├── helpers/shared-services/[feature]_db_service.py
└── fixtures/[platform]/sit.yaml
```

**Forbidden:**
- Hard-coded test data (use `fixtures/*.yaml`)
- Hard-coded Thai/English text in keywords — use `Labels.yaml` for UI text
- `Sleep` usage (use `Wait Until Element Is Visible`)
- `xpath` as first resort (use `accessibility_id` or `id`)
- Hard-coded credentials (use `.env`)
- Mixed platform locators
- Divergent keyword names between Android and iOS

## 2. Code Review

Static quality audit — no running tests.

**Check against:**
- rules/robot/rf-coding-standards.md (all parts)
- Platform-specific rules (android.md or ios.md)
- Identical Naming across platforms
- AAA pattern, mandatory tags, [TC-xxxx] prefix
- Expert Gems implementation (Hybrid Setup, self-healing logs)
- Architecture compliance: asset reuse, DB strategy, Unified Keyword Naming (`rules/robot/rf-coding-standards.md` DIFF 4)
- 1-to-1 mapping between the plan's test steps and actual Keywords

**Output:** APPROVED or NEEDS_FIX with issue list.

## 3. Test Execution

Run tests and capture results.

**Steps:**
1. Verify .robot file exists and Robot Framework is installed
2. Run: `robot --outputdir results --variable ENV:sit --console dotted [path]`
3. Parse `output.xml` — total, passed, failed, error messages, screenshot paths
4. On failure → `skills/ai-sdlc/references/qa-automation-loop.md`'s Test Execution → Heal escalation
5. Record lessons to Reflexion Log — only technical patterns (custom keyboards, page source quirks, device-specific timeouts, locator stability)

## 4. Self-Healing (Reflexion Pattern)

**Impact Analysis (MANDATORY before any fix)** — 3-tier concept + escalation rule shared
across platforms, see `skills/ai-sdlc/references/qa-automation-loop.md`. Mobile terminology:

| Classification | Scope | Action |
|---|---|---|
| 🟢 Isolated | Only failing test uses this keyword | Fix directly |
| 🟡 Shared | 2+ tests use same keyword/helper | Ensure backward-compatible |
| 🔴 Cross-platform | Used in both Android + iOS | Verify Identical Naming preserved |

**Error triage** (Environment-vs-Code split shared across platforms, see
`skills/ai-sdlc/references/qa-automation-loop.md`): Environment (skip) = Appium server not
reachable, device not found, VPN. Code (heal) = element not found, keyword not found,
assertion failed, timeout.

**Fix by error type:**

| Error | Fix |
|-------|-----|
| Element not found | Use accessibility_id, check XML source, verify setup |
| Timeout | Add an explicit 'Wait Until...' on the condition, check Deep Link; raise a timeout only with a measured reason |
| Assertion failed | Verify YAML data, check Hybrid setup, fix AAA pattern |
| Keyword not found | Check Library/Resource import, check Identical Naming |
| Flaky mobile | Re-fetch the locator, wait on an explicit condition (never `Sleep`) |

**Rules:**
- Self-heal discipline (1 attempt, escalation, logging) — `skills/ai-sdlc/references/qa-automation-loop.md`
- Never delete keywords or tests
- Ensure Identical Naming preserved after fix

## Test Results & Reflexion Log — Write to Audit Trail (MANDATORY)

Format, location, and purpose are shared across platforms — see
`skills/ai-sdlc/references/qa-automation-loop.md`'s Test Results and Reflexion Log sections.
This platform's Test Results context line: `Platform: [Android/iOS] | ENV: [SIT/UAT]`.

## 5. Python Database Writer

Follow `references/python-db.md` (steps and rules for the DB config and service).
