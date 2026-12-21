# Dev + QA Pattern — Unified Architectural & Testing Standard

> **Pattern Type:** Architectural & Engineering Standard (Dev & QA)  
> **Status:** Active Canonical Standard across all projects  
> **Parent:** `rules/ai-sdlc-workflow.md`  
> **Principle:** "A Pattern, not a copy-paste template" — defines boundaries, invariants, tagging conventions, and automated test barriers rather than rigid boilerplate.
> **Layer rules, stack adapters and the project-map template now live in [references/layering/](layering/principles.md).** Section 5 states the guard contract; the code is in the adapters.

---

## 1. Tagging: `[LAYER-KIND]`

Applies to every project and stack (web, mobile, game, tooling). Load when naming a scenario, test, or task, or when deciding which kind of test a behavior needs.

| Part | Value | Meaning |
|---|---|---|
| **Layer** | `BE` | Logic and data with no UI: services, APIs, domain rules, pure calculations |
| | `FE` | What the user sees or touches: screens, components, game actors/shaders |
| **Kind** | `BL` | Business Logic: one rule, possibly several steps, inside one module |
| | `UT` | Unit Test: one function, known input → known output (parity/golden-value checks are UT) |
| | `IT` | Integration Test: two or more modules, persistence, or a real boundary (API + DB, state + save/load) |

Combine freely: `[BE-BL]`, `[BE-UT]`, `[BE-IT]`, `[FE-IT]`. Rule of thumb:
- One function → `UT`
- One business rule across a few steps → `BL`
- Two or more modules or persistence → `IT`

Scenario title: `[LAYER-KIND][Success|Alternative|Edge|Security] verb + object + context`. Where the scenario tool's `[UI]/[API]/[Mobile]` TestType is also useful, put it first: `[API][BE-BL][Success] …`. The scenario/test ID (`[TS-…]`/`[TC-…]`, per `rules/ai-sdlc-workflow.md`) is unchanged; the tag is in addition to it.

---

## 2. Dev Pattern — The 5 Structural Layers

To prevent calculation drift, missing translations, and visual styling erosion, Dev code follows a **5-Layer Separation of Concerns**:

```
┌─────────────────────────────────────────────────────────────────────────┐
│                      5. QA Architecture Guard                           │
│     (Automated regex/AST scanner running in unit test runner < 100ms)    │
│   • 0 Missing Keys  • 0 Language Literals  • 0 Hex  • 0 Raw Font Sizes  │
└────────────────────────────────────┬────────────────────────────────────┘
                                     │ verifies invariants
                                     ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                         4. Presentation UI (FE)                         │
│              (React / Vue / Svelte / SwiftUI / Flutter)                 │
│         Visual composition only • Dispatches user actions               │
└──────────────┬─────────────────────┬─────────────────────┬──────────────┘
               │                     │                     │
               ▼                     ▼                     ▼
┌─────────────────────────┐ ┌─────────────────┐ ┌─────────────────────────┐
│     1. Domain Core (BE) │ │ 2. Design Tokens│ │ 3. Translator / Strings │
│   (Math / Rules / DCA)  │ │ (Colors / Fonts)│ │  (TH_STRINGS / EN_...)  │
│  • Pure Functions       │ │ • Semantic Hex  │ │ • Single source of text │
│  • Headless & Portable  │ │ • Type Scale    │ │ • Parameterized Labels  │
│  • Zero DOM or React    │ │ • Theme Mapping │ │ • Zero hardcoded text   │
└─────────────────────────┘ └─────────────────┘ └─────────────────────────┘
```

1. **Domain Core (`*-core` / `logic/`):** Pure mathematical & business rules (zero DOM, zero framework dependencies).
2. **Design Tokens (`config/colors.*`, `config/typography.*`):** Central visual contract (zero raw hex or font sizes in components).
3. **Translator Dictionary (`strings.*`, `translations/`):** Central textual contract (zero language literals in logic or UI).
4. **Presentation UI (`ui/`, `components/`):** Visual assembly & event dispatching (delegates math to Core, styling to Tokens, labels to Translator).
5. **QA Architecture Guard (`tests/architectureGuard.test.*`):** Automated static/regex assertions running in CI/Vitest that fail immediately if any layer boundary is breached.

A bug that recurs gets a guard, not a reminder in prose: add a lint rule, guard test or type check that fails on the old pattern. Its error message names the root-cause fix (for example "use the core helper, do not inline the formula"), so the next agent fixes the cause instead of working around it.

---

## 3. Dev Implementation Invariants & Rules

1. **The Headless Domain Core:**
   - Business/domain rules live in the BE layer; FE calls them and never computes a domain rule itself. Pure client-side view-logic cores (`core.js` / `*.ts`) are headless modules tested via `[FE-UT]`.
   - *Placement Test:* Can this function run in a plain Node/Python process without a browser, DOM, React context, or network mocks? If yes → belongs in Core.
   - *Language Decoupling:* Core logic must NEVER hardcode human language strings. If a calculation produces labeled output, it accepts an optional `labels` parameter with defaults imported from a string module.
   - *Formula Parsing:* User formula inputs (e.g. `"65000+2500"`) must be evaluated through a safe arithmetic parser (`evalExpression`) in Core, never raw `eval()`.
2. **Check Before Adding (Reuse Analysis):** `phase2-existing-asset-scan.md`; extending a shared function follows `phase2-reuse-retest.md`.
3. **Single Source of Visual Truth (Tokens):**
   - All colors resolve from `COLORS.*` or semantic CSS variables (`var(--bg)`, `var(--surface)`). Never inline `#hex` or `rgba()`.
   - All font styles resolve from `TYPOGRAPHY.*`. No numeric font sizes (`fontSize: 14` ❌) or arbitrary Tailwind classes (`text-[10px]` ❌).
4. **Single Source of Textual Truth (Translator):**
   - Every user-visible word, button label, table header, aria-label, and AI prompt template lives in translation dictionaries (`strings.js` or `translations/*.js`).
   - Dynamic interpolations use pure formatter functions (`LBL_MONTHS_LEFT: (m) => ...`).
   - No inline fallbacks (`label || 'Default'` ❌). If a key is missing, CI must fail.
5. **Shared UI Primitives (`*-ui`):**
   - When UI elements are reused across distinct applications (`Card`, `MoneyInput`, `BreakdownTile`, `ChipButton`, `ProgressBar`, `Stepper`), extract them to a shared package (`@<scope>/<domain>-ui`).

---

## 4. QA Verification Pattern — Dual-Layer Testing

QA mirrors the 5-layer separation rather than creating ad-hoc test monoliths. Align directly with `rules/playwright/pw-coding-standards.md` and `skills/ai-sdlc/references/dev-qa-handoff.md`:

```
tests/
├── shared-fixtures/[system]/[feature]/[feature]SharedData.ts   # 1. Single Source of Truth: Business Scenarios & Matrix
├── api-testing/tests-api/[system]/[feature]/[feature].spec.ts  # 3. Business-logic matrix through the API, no browser
├── web-testing/pages/[system]/[feature]/[feature]Page.ts       # 2. Page Object Model: Encapsulates Layer 4 DOM & Actions
└── web-testing/tests-web/[system]/[feature]/[feature].spec.ts  # 4. Web E2E: user journeys and logic on screen
```

Folder layout follows `rules/playwright/pw-coding-standards.md` (mobile: `tests/mobile-testing/`, `rules/playwright/mobile.md`).

1. **Scenario Design:** the `test-scenario` skill (Success, Alternative, Edge batches).
2. **Shared Scenario Fixtures (`shared-fixtures/`):**
   - Business test scenarios (e.g. tax brackets, job switches, bonus types, boundary values) live in `shared-fixtures/` as pure data.
   - Zero DOM locators and zero assertions inside fixtures.
   - Shared between headless logic tests and browser UI tests.
3. **QA verifies the business logic (`api-testing/tests-api/`):**
   - Runs the whole scenario matrix (tax brackets 0%–35%, ceilings, overflow rules) through the API that exposes the rule, without a browser, so QA verifies the logic at a public seam.
   - No API (the logic runs only in the client)? The matrix runs in `tests-web/` as one parameterized spec over the shared fixtures.
   - Dev's own core unit tests (`[BE-UT]`/`[FE-UT]`, § 8.2) are the Phase 4 tier; they never replace this QA verification.
4. **Page Object Model (`pages/`):**
   - Encapsulates Layer 4 (Presentation UI) DOM locators (`getByTestId`, semantic buttons, form controls).
   - Test specs must NEVER call raw `page.locator(...)` directly; all interactions go through domain methods (e.g. `await pageObj.fillSalary('65000')`).
5. **Browser E2E Tests (`web-testing/tests-web/`):**
   - Runs against real browsers via Playwright to verify rendering, reactive state recalculations, and visual badges.
   - Tests the journeys, and the logic as the user sees it (values on screen); the full matrix stays in `tests-api/` when an API exists.
6. **Negative Controls:**
   - A parity/comparison harness needs a negative control: break one reference value and the run must FAIL.

---

## 5. Continuous Architecture Guard (Automated Static Invariants)

Instead of relying on human vigilance or manual review checklists, every project has an automated **Architecture Guard** test (`tests/architectureGuard.test.*` or `tests/architecture_guard_test.py`), run by the default test command and fast (<100ms). It checks four invariants (missing translation keys, language literals, hex colours, raw font sizes) plus core import boundaries. The code is in [`layering/adapter-js-ts.md`](layering/adapter-js-ts.md) and the other adapters; guard rules are in [`layering/principles.md`](layering/principles.md).

---

## 6. Anti-Patterns & Traps

| Anti-Pattern | Why It Fails | Pattern Solution |
|---|---|---|
| **The Inline Fallback Trap** (`UI_STRINGS.FOO \|\| 'Default'`) | Masking missing keys. Defeats bilingual translation and leaks untracked strings into the UI. | Remove fallback. If key is missing, let Architecture Guard fail in CI. |
| **The Chart/Canvas Hex Trap** (`backgroundColor: '#10b981'`) | Breaks dark/light theme switching and fractures color updates. | Import `COLORS` and use `COLORS.EMERALD` or `withOpacity(COLORS.EMERALD, 0.2)`. |
| **The Template Duplication Trap** (Copying a calculation helper into 3 components) | Calculation drift. When formulas update, duplicate files diverge. | Extract logic to `*-core` or `src/logic/` with 100% unit test coverage. |
| **The Arbitrary CSS Override Trap** (`text-[10.5px]`, `fontSize: 13`) | Destroys typographical rhythm and causes visual clutter. | Map to nearest semantic type scale token (`TYPOGRAPHY.TEXT_MICRO` or `TEXT_LABEL`). |
| **The Monolithic State-Math Hook** (Mixing 400 lines of math inside a React hook) | Impossible to test in headless CI without DOM mocks. | Separate into pure calculation functions (`taxLogic.js`) called by a slim state hook (`useTaxState.js`). |
| **The Ad-Hoc Test Monolith Trap** (Creating one-off scenario folders with hardcoded locators and assertions) | Fractures test standards and makes tests brittle to DOM refactors. | Follow `pw-coding-standards.md`: `shared-fixtures/` + logic matrix in `tests-api/` + Page Object `pages/` + browser `tests-web/`. |

---

## 7. Definition of Done Checklist (Dev & QA)

A feature adhering to this pattern is only **Done** when:
- [ ] **Pure Core:** Business/domain rules live in BE (`[BE-UT]`) and pure client-side view-logic cores live in headless modules (`[FE-UT]`), both with 100% unit test coverage.
- [ ] **Zero Language Literals:** All UI text, error alerts, and aria-labels are declared in translation files (see Section 8 for the documented-scope exception for small single-language tools).
- [ ] **Zero Rogue Hex:** All color styles resolve through semantic tokens or CSS variables.
- [ ] **Zero Rogue Fonts:** All font sizes and stacks resolve through typography tokens.
- [ ] **Automated Guard Green:** `tests/architectureGuard.test.*` executes and passes cleanly with 0 violations.
- [ ] **Decoupled Tests:** QA verifies the business-logic matrix in `tests-api/` (or `tests-web/` when there is no API), Web E2E flows use Page Objects in `tests-web/`, and scenarios reside in `shared-fixtures/`; Dev's core unit tests are separate.
- [ ] **Per-Project Mapping:** Each project specifies which folders are BE and FE in `PROJECT_STRUCTURE.md`.

---

## 8. Cross-Stack Analysis Before Implementation

Repositories span multiple stacks (**Swift**, **JS/TS**, **Python**, **Python + Vanilla JS** hybrids); syntax and folder names differ, **but the separation principle is identical**:

1. **Analyze Role Before Writing or Moving Code:** read the repo's `PROJECT_STRUCTURE.md` and `ARCHITECTURE.md` first, then classify each target file by role, not by extension or folder name. Roles, the placement rule and import rules: `layering/principles.md` § Roles, not folder names (tokens and strings are layers 2-3 in § 2; placement test: § 3.1).
2. **Test Every Pure `core` Layer Directly (`[BE-UT]` / `[FE-UT]`):** static architecture guards alone do not verify behavior. Every pure `core` module must have headless unit tests in its native test runner (`unittest`/`pytest`, `node --test`/`Vitest`, or `XCTest`).
3. **Enforce Stack-Accurate Guards & Explicit Policy Scope:** guard forms, relative imports and negative controls are in `layering/principles.md` § Guard rules and the stack adapters. Where a small single-language tool intentionally omits a full Translator/i18n layer, document that scope explicitly in `ARCHITECTURE.md` rather than silently bypassing the pattern.
