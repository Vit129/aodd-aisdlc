---
name: playwright-testing
description: >
  Write, run, fix or heal Playwright / Mobilewright tests for web, API and mobile: "เขียน Playwright test", "รัน e2e", "test fail แก้ให้", "fix failing tests", visual regression, axe-core accessibility, component tests. Not for discussion-only questions about testing, or unit tests outside Playwright.
version: 1.3.1
last_improved: 2026-12-23
---

# Playwright Testing

## Required Context

| Dependency | Purpose |
|-----------|---------|
| `rules/playwright/` | MUST read before writing/reviewing any code (`pw-coding-standards.md`, `api.md`, `web-ui.md`; mobile apps: `mobile.md`) |
| `rules/data-testid-mapping.md` | MUST read before naming a `data-testid` or a mobile accessibility id |
| `rules/coding.md` & `rules/ai-sdlc-workflow.md` | Core engineering principles and verification gates |
| `references/runtime-inspection.md` | Navigate, screenshot, inspect live pages via plain `npx playwright` commands |
| `knowledge/` (project memory) | Project patterns & lessons learned — prevent repeat failures |

## When to Load Each Reference

| User says | Load |
|-----------|------|
| "check Playwright standards", "Playwright rules", "coding standards" | `rules/playwright/` (`pw-coding-standards.md`, `api.md`, `web-ui.md`, `mobile.md`) + `rules/data-testid-mapping.md` |
| "review test code", "check quality", "audit test" | `references/playwright-code-review.md` |
| "write tests", "run tests", "fix failing tests", "heal failures" | `references/workflow.md` |
| "add test", "quick fix", "patch test" | `references/quick-automation.md` |
| "generate DB config", "create test data service", "seed database" | `references/db-writer.md` |
| "convert recording", "I recorded with Codegen" | `references/recorder.md` |
| "visual regression", "screenshot test", "UI looks wrong" | `references/visual-regression.md` |
| "accessibility test", "axe-core", "WCAG", "a11y" | `references/accessibility.md` |
| "component test", "mount component", "ct test" | `references/component-testing.md` |
| "offline test", "network mock", "mock API" | `references/workflow.md` § Mock Layer; live mock in a session: the `playwright-cli` manual (`rules/playwright/cli-session.md`) |
| "explore API", "discover endpoints", "explore-to-test" | `references/explore-to-test.md` |
| "property test", "fast-check", "invariant test" | `references/property-testing.md` |
| "why did it fail", "inspect live app", "debug in browser" | `references/runtime-inspection.md` |

## Key Rules

Selector/wait/`waitForTimeout` rules live in `rules/playwright/` (loaded via Required Context above) — not restated here. Workflow-specific rules only:

- Self-heal exhausted (`workflow.md`'s Test Execution/Self-Healing sections: 1 attempt only, no retry loop) → switch to root-cause debugging (reproduce, trace the failing path, falsify one hypothesis at a time); don't keep retrying yourself
- Uploading results to an issue tracker (Jira, an Azure DevOps board, etc.) is project-specific plumbing — write a small upload script for your tracker if you need it; don't hardcode one vendor's API here

## Gotchas

- **Selector breaks after UI refactor** — hardcoded CSS/text selectors break silently (`rules/playwright/` § Locators).
- **Healing loop overwrites correct assertions** — auto-heal can change `toEqual` to `toContain` just to pass. Always review healed assertions before committing.
- **Page Object state leak between tests** — shared PO instances carry state across tests. Instantiate fresh PO in each test's Arrange block.
- **Computed totals drift with no test change** — the app treats a missing flag as on (`flag !== false`), so a fixture without that key pulls in extra data. Set every optional boolean the page reads explicitly in the fixture.
- **Element moved behind a tab** — the locator is right but the element is never visible, so the click times out. Check the live DOM first, then add a tab-switching method to the Page Object and call it inside the action, not in each spec.
- **Screenshot baseline mismatch on CI** — macOS vs Linux font rendering differs. Always generate baselines on CI, not locally.
- **DB seed not cleaned up** — data written via db-writer persists and pollutes later tests. Always teardown in `afterEach` or use transaction rollback.
- **Automated visit wipes real data** — a dev server wired to production backends will happily save from a headless run. Before any automated visit, stub every write (`page.route('**/*', r => r.request().method() === 'POST' ? r.fulfill(...) : r.continue())`) and GET-snapshot the remote data first.
- **Generated report shows as modified after a run** — `git status` lists `playwright-report/` or `test-results/` files: they were committed before the `.gitignore` entry (ignore does not apply to tracked files). Check `git ls-files <report-dir>`; untrack with `git rm --cached <file>` and commit, never restore-and-forget. A tracked report dirties the tree on every run and voids audits that check for writes.
- **`Executable doesn't exist … chromium-NNNN`** — browsers not installed for this project: `npx playwright install chromium`. A CLI proxy (RTK) may hide this behind a generic error; read its raw log.

## Verification

Before declaring implementation complete:
- [ ] `rules/playwright/` loaded before writing code, and `knowledge/` checked before adding a pattern
- [ ] Tests pass locally; a test that passes locally and fails on CI is a real finding, never ignored or skipped as flaky
- [ ] Every interactive element used has a `data-testid`; a test with more than 3 assertions is split when it checks several things
- [ ] **pw-code-review**: the `references/playwright-code-review.md` checklist passed as your own check before handoff (merge review stays with `/sdlc-review`)

## Human-in-the-Loop Points

| Step | Approval | When |
|------|----------|------|
| Test architecture proposal | Pick approach (POM vs helper-based) | Before scaling to all scenarios |
| First spec file written | Confirm pattern | Before generating the rest |
| Self-heal exhausted (workflow.md's attempt cap) | Accept heal / manual fix / skip test | After heal attempts run out |
| Before committing healed code | Review weakened assertions | Every heal |

## Bug Life Cycle Integration (GUARD state)

When writing a regression test after a bug fix, this skill is the GUARD state:

```text
bug-hunt (FIX) — fix validated
      ↓
playwright-testing ← YOU ARE HERE (GUARD) — regression test
      ↓
incident-record (CLOSED) — document root cause
```

Regression test rules:
- Must fail without the fix applied, pass with it
- Name it with the bug reference: `[TC-XXXX][LAYER-KIND] regression: {bug description}`
- Tag `@regression` for easy filtering
- After GUARD passes → offer to write an incident record (`skills/ai-sdlc/references/incident-record.md`)
