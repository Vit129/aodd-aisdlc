# Explore-to-Test Workflow

Combined workflow using Chrome DevTools MCP + Playwright CLI + Extension + AI to produce complete test suites (API + Web UI) from scratch.

## When to use
- Starting QA automation for a new feature with no existing tests
- Need both API and Web UI tests
- Want to capture real API behavior before writing tests
- Feature has complex login/auth flow

## Tool Roles

| Tool | Role | Token Cost | Output |
|------|------|-----------|--------|
| Chrome DevTools MCP | **Explore** — discover APIs + UI state | Medium | API spec knowledge |
| Playwright CLI (`requests`, `request <n>`) | **Capture** — responses for mock data | Low | mock data in `[feature]Mock.ts` |
| Extension Record & Play | **Scaffold** — record user actions | 0 (human) | `.spec.ts` skeleton |
| Playwright CLI (`@playwright/cli`) | **AI Navigate** — agent browses when needed | Low (file-based) | snapshots on disk |
| AI agent | **Complete** — assertions + edge cases | Token-efficient | Final test code |

## Full Workflow

### Step 1: Explore with Chrome DevTools MCP

AI agent explores the app to discover API contracts:

```
1. navigate_page → login page
2. take_snapshot → see form elements
3. fill + click → login
4. list_network_requests (xhr, fetch) → see all API calls
5. get_network_request (reqid) → get request/response body
```

**Output:** API knowledge document:
```markdown
## API Endpoints Discovered
| Method | Endpoint | Request Body | Response |
|--------|----------|-------------|----------|
| POST | /api/profile/get-user-info | {"email":"...","state":"normal"} | user profiles |
| POST | /api/dummy/dashboard/list | {"page":1,"size":20,...} | paginated list |
| GET | /api/dummy/dashboard/cards | — | card counts |
```

### Step 2: Capture responses for mock data

```bash
playwright-cli -s={feature} open https://[app-url]/login --idle-timeout=0 --persistent
# log in, walk every page the feature tests
playwright-cli requests        # pick the feature's API calls only
playwright-cli request 5       # request + response body of one call
playwright-cli close
```

- Save each picked response as mock data keyed `METHOD:/path` in the feature's `[feature]Mock.ts`
  (`references/workflow.md` § Mock Layer); skip analytics, assets and tracking.

### Step 3: Scaffold with Extension (optional)

Human records happy path actions in VS Code:
- Click Record → interact with app → Stop
- Gets `.spec.ts` with actions (no assertions)

### Step 4: AI Completes the Test

Using knowledge from Step 1 + mock data from Step 2 + scaffold from Step 3:

```typescript
import { test, expect } from '@playwright/test'
import { isServiceUp, setupMock, mockResponses } from '../../../../shared-fixtures/your-app/dashboard/dashboardMock'
import { L } from '../../../fixtures/your-app/dashboard/dashboardLabels'

test.describe('[TS-0001] Dashboard', () => {
  let serviceUp = true
  test.beforeAll(async ({ request }) => {
    serviceUp = await isServiceUp(request, BASE_URL)
  })
  test.beforeEach(async ({ page }) => {
    if (!serviceUp) {
      await setupMock(page, BASE_URL, mockResponses)
    }
  })

  test('[TC-0001][FE-IT] shows correct card counts', async ({ page }) => {
    // Arrange — from Extension scaffold
    await page.goto('/salesreturn/dashboard')

    // Assert — AI adds from Chrome DevTools knowledge
    await expect(page.getByTestId('crd_returns_dashboardPage')).toContainText('125')
    await expect(page.getByTestId('crd_creditNotes_dashboardPage')).toContainText('50')
    await expect(page.getByTestId('crd_debitNotes_dashboardPage')).toContainText('200')
  })

  test('[TC-0002][FE-IT] disabled buttons for completed requests', async ({ page }) => {
    await page.goto('/salesreturn/dashboard')

    // AI knows from snapshot that "Completed" rows have disabled buttons
    const completedRow = page.getByTestId('crd_requestRow-REQ20230901010_dashboardPage')
    await expect(completedRow.getByRole('button', { name: L.btnEdit })).toBeDisabled()
  })

  test('[TC-0003][FE-IT] shows error on API failure', async ({ page }) => {
    // Error case — always mock
    await page.route('**/api/dummy/dashboard/list', route =>
      route.fulfill({ status: 500, body: '{"error":"Internal"}' })
    )
    await page.goto('/salesreturn/dashboard')
    await expect(page.getByTestId('lbl_errorState_dashboardPage')).toContainText(L.msgLoadError)
  })
})
```

## Decision Matrix: Which Tool When

```
"I do not know the API at all"
  → Chrome DevTools MCP (explore)

"I know the API and want to mock it"
  → Playwright CLI requests (capture once) + setupMock

"I want a test script fast"
  → Extension Record (scaffold actions)

"I want assertions + edge cases"
  → AI agent (complete from knowledge)

"The AI needs to see the page state"
  → Playwright CLI (token-efficient navigate)
```

## Comparison: Explore Tools

| Capability | Chrome DevTools MCP | Playwright CLI |
|---|---|---|
| See network requests | ✅ | ✅ (`requests`) |
| See request/response body | ✅ | ✅ (`request <n>`) |
| See DOM/UI state | ✅ (snapshot) | ✅ (snapshot) |
| See console logs | ✅ | ✅ (`console`) |
| Interactive (real-time) | ✅ | ✅ |
| Mock a response live | ❌ | ✅ (`route`) |
| Token cost | Medium | Low |

## Integration with Existing Skills

This workflow feeds into:
- **Phase 2 (`skills/ai-sdlc/phases/phase2-architect-design.md`)** → API spec from Step 1 informs the design (`skills/ai-sdlc/references/dev-qa-handoff.md`'s Schema Consistency Check)
- **playwright-testing/references/workflow.md** → Step 4 follows Write → Review → Execute → Heal
- **playwright-testing/references/workflow.md** § Mock Layer → Step 2-4 mock data and `setupMock`

## Rules
- Always explore (Step 1) before designing architecture — never assume API contracts
- Mock data is per-feature, stored in `tests/shared-fixtures/[system]/[feature]/`
- Extension scaffold is optional — AI can write from scratch using explore data
- Error cases MUST use `page.route()`, never the real service
- Re-explore when API changes (new version, new fields)
- Document discovered APIs in `$AODD_PLANS/<slug>/` for team reference
