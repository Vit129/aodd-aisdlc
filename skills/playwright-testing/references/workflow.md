# Playwright Workflow

Write → Review → Execute → Heal. The full test automation cycle.

## 1. Code Writer

Generate Playwright test files from architecture design.

**Input:** Architecture Design + Test Structure Blueprint from implementation plan.

**Steps:**
1. Read coding rules from `rules/playwright/` (`api.md`, `web-ui.md`, or `mobile.md` + `pw-coding-standards.md`) + `rules/data-testid-mapping.md` — ALL parts
2. Read architecture and test structure blueprint from implementation plan
3. Check Existing Asset Scan results (`skills/ai-sdlc/phases/phase2-existing-asset-scan.md`) — reuse or import existing templates/helpers instead of creating from scratch
4. Create directory structure (mkdir -p) — folders kebab-case
5. Generate fixtures — `[feature]Data.ts` with environment-specific data and `[feature]Labels.ts` with TH/EN UI labels
6. Generate schemas — `[feature]Schema.ts` (API mode, AJV)
7. Generate helpers/pages — implement EXACTLY as designed in architecture
8. **Generate mock interceptors (Web UI)** — see Mock Layer rule below (API uses `api.md` fallback; Mobile uses backend/app-flag fakes per `mobile.md`)
9. Generate spec files — AAA pattern, mandatory tags, test.step()
10. Update `package.json` — per `rules/playwright/pw-coding-standards.md` § Hybrid Execution Strategy

## Mock Layer (Web UI — TDD Red Phase)

Web UI tests MUST be runnable before backend exists. Always create `page.route()` mock interceptors alongside Web UI specs (never intercept OAuth calls per `rules/playwright/web-ui.md`; API tests use `api.md` fallback; Mobilewright tests run against the real service or backend/build-flag fakes per `rules/playwright/mobile.md`).

### Rule

Every Web UI spec file MUST have a corresponding mock handler. Tests use the real service when it is up and fall back to the mock when it is down (pattern below).

### Pattern: health check + auto-fallback

```typescript
// tests/shared-fixtures/[system]/[feature]/[feature]Mock.ts
import { Page, APIRequestContext } from '@playwright/test'

export async function setupMock(page: Page, baseUrl: string, mockData: Record<string, unknown>) {
  await page.route(`${baseUrl}/**`, async route => {
    const url = route.request().url()
    const method = route.request().method()
    const key = `${method}:${new URL(url).pathname}`
    if (mockData[key]) {
      const { status, body } = mockData[key] as { status: number; body: unknown }
      await route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
    } else {
      await route.continue()
    }
  })
}

export async function isServiceUp(request: APIRequestContext, url: string): Promise<boolean> {
  try {
    const res = await request.get(`${url}/health`, { timeout: 3000 })
    return res.ok()
  } catch {
    return false
  }
}
```

```typescript
// Check service health once in beforeAll, then attach page.route() per test in beforeEach
let serviceUp = true;

test.beforeAll(async ({ request }) => {
  serviceUp = await isServiceUp(request, BASE_URL);
  if (!serviceUp) {
    console.warn('⚠️ Service unavailable — using mock data [PARTIAL_MOCK]');
  }
});

test.beforeEach(async ({ page }) => {
  if (!serviceUp) {
    await setupMock(page, BASE_URL, mockResponses);
  }
});
```

### Mock data location

```
tests/shared-fixtures/
└── [system]/
    └── [feature]/
        └── [feature]Mock.ts    ← mock responses + setupMock + isServiceUp
```

### Rules

- NEVER skip tests when service is down — always run with mock
- Tag warning/annotation output with `[PARTIAL_MOCK]` when using mock
- Capture real responses with `playwright-cli requests` / `request <n>` (`references/explore-to-test.md` Step 2) so mock responses match API shapes exactly
- When the service comes up, the auto-switch needs no edit; keep the mock file for error and edge cases
- Error scenarios (4xx, 5xx) on Web UI MUST always use mock — never depend on real service to produce errors

**Structure, Naming & Forbidden Patterns:** Follow `rules/playwright/pw-coding-standards.md` (§ Project Structure & Layer Roles, `api.md`, `web-ui.md`, `mobile.md`), `rules/data-testid-mapping.md`, and `skills/playwright-testing/references/db-writer.md` (dynamic `await import('pg')`).

**Labels pattern (MANDATORY for Web UI):**
```typescript
// fixtures/[SYSTEM_KEBAB]/[SYSTEM_FEATURE_KEBAB]/[systemFeature]Labels.ts
export const flightBookingLabels = {
  th: {
    btnSelectFlight:  'เลือก',
    btnSearchFlights: 'ค้นหาเที่ยวบิน',
    btnConfirmBooking:'ยืนยันการจอง',
  },
  en: {
    btnSelectFlight:  'Select',
    btnSearchFlights: 'Search Flights',
    btnConfirmBooking:'Confirm Booking',
  },
}

// In page object or spec
import { flightBookingLabels } from '../../fixtures/japan/flight-booking/flightBookingLabels'
const L = flightBookingLabels[process.env.LANG ?? 'th']

await page.getByRole('button', { name: L.btnSearchFlights }).click()
// scoped list item: Hybrid pattern in rules/data-testid-mapping.md § Usage
```

## 2. Code Review

Static quality audit before execution — no running tests.

**Check against:**
- `rules/playwright/` coding standards compliance (all parts)
- Architecture matches blueprint
- DB methods follow strategy (seed/verify/cleanup)
- No forbidden patterns
- JSDoc/TSDoc on helper functions where helpful (project's documentation language)
- Package.json scripts complete (SIT+UAT, CLI+GUI)
- Lessons Applied from implementation plan
- Self-Healing Ready: descriptive actions + proper logging

**Review classification:**

| Type | Description | Priority |
|------|-------------|----------|
| logic_bug | Test logic doesn't match requirement | Fix immediately |
| arch_mismatch | Code doesn't follow architecture design | Fix before next phase |
| code_quality | Style/naming/pattern violation | Fix during review |
| forbidden_pattern | Uses forbidden API | Fix immediately |

**Output:** APPROVED or NEEDS_FIX with issue list (severity, file, line, suggestion).

## 3. Test Execution

Run tests and capture results.

**Steps:**
1. Verify test file exists and Playwright is installed
2. Run with `--reporter=line` (minimal output for AI context)
3. Read the line output — total, passed, failed, error messages (add `--reporter=line,json` only when a report file is needed)
4. On failure → `skills/ai-sdlc/references/qa-automation-loop.md`'s Test Execution → Heal escalation
5. Record lessons to Reflexion Log — only technical patterns, ignore env issues
6. Cleanup recordings: if all tests pass and Web UI, offer to delete `test-*.spec.ts` recorder files

## 4. Self-Healing (Reflexion Pattern)

Analyze failures and auto-fix code.

**Impact Analysis (MANDATORY before any fix)** — 3-tier concept + escalation rule shared
across platforms, see `skills/ai-sdlc/references/qa-automation-loop.md`. Playwright terminology:

| Classification | Scope | Action |
|---|---|---|
| Isolated | Fix affects only 1 spec file | Fix directly |
| Shared | Fix affects helper/page used by multiple specs | Check all dependent specs, ensure backward compatibility |
| Cross-layer | Fix affects shared-fixtures or auth used by API+Web+Mobile | Warn user, get approval before fixing |

**Visual-First Debugging (before changing code):**

Follow `references/runtime-inspection.md` to reproduce in `--headed`/`--debug`/`--trace` mode and inspect the live app before modifying any code. **Take a screenshot after every action (mandatory):**

```typescript
// 3. Screenshot at point of failure (see runtime-inspection.md § 6)
await page.screenshot({ path: 'step-01-initial.png', fullPage: true });

// 4. Inspect the DOM/element in question (see runtime-inspection.md § 4)
const count = await page.getByTestId('tbl_flightResults_flightSearchPage').count();
```

Checklist:
- Screenshot: is the element actually visible?
- Layout: is the page broken?
- Text: does the text match exactly? (case-sensitivity, whitespace, Thai characters)
- Modal: is there an unexpected popup blocking the element?
- Loading: is the page still loading?

**Error triage** (Environment-vs-Code split shared across platforms, see
`skills/ai-sdlc/references/qa-automation-loop.md`): Environment (skip) = 500 errors, VPN,
connection refused. Code (heal) = element not found, assertion failed, timeout (selector).

**Fix by error type:**

| Error | Fix |
|-------|-----|
| Element not found | Check locator priority, verify case-sensitivity and nested modal layers |
| Timeout | Check selector/endpoint/data, add `waitForResponse` or web-first assertion; fix cause rather than raising timeout |
| Click intercepted | Close modal first, scroll into view |
| Assertion failed | Verify test data, add waitFor assertion |
| Flaky | Use fixed seed, mock external APIs |

**Rules:**
- Self-heal discipline (1 attempt, escalation, logging) — `skills/ai-sdlc/references/qa-automation-loop.md`
- Never delete functions or change architecture
- MUST run impact analysis before fixing shared code

## Test Results & Reflexion Log — Write to Audit Trail (MANDATORY)

Format, location, and purpose are shared across platforms — see
`skills/ai-sdlc/references/qa-automation-loop.md`'s Test Results and Reflexion Log sections.
This platform's Test Results context line: `ENV: [SIT/UAT] | Mode: [CLI/GUI]`.

## Bug Report Template (When QA cannot self-heal)

When the single self-heal attempt fails, or the bug is a logic issue that needs deeper root-causing:

```markdown
## 🐛 Bug Report — [TC-XXXX] [Test Name]

**Date:** YYYY-MM-DD
**Reporter:** QA
**Severity:** Critical | High | Medium | Low

### Symptom
[Explain what is observed — error message, wrong behavior]

### Steps to Reproduce
1. [step 1]
2. [step 2]
3. [step 3]

### Expected vs Actual
- Expected: [What should have happened]
- Actual: [What actually happened]

### Environment
- ENV: SIT | UAT
- Test data: [testId or seed data used]
- Browser/Platform: [If relevant]

### Reflexion Log Reference
[Link or paste the entry from the Reflexion Log]

### Hypothesis
[What QA thinks the root cause might be — optional but very helpful for Dev]
```

**Location:** the feature's `audit.md` (same file as the Reflexion Log, `qa-automation-loop.md`) → add a `## Bug Reports` section; the bug then goes through `/debug`
**Notify:** the Dev who owns that feature
