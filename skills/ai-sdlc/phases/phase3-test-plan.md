# Phase 3 — QA-Design (scenario + skeleton, RED)

> Load when you start Phase 3. Parent: `rules/ai-sdlc-workflow.md`.


On the Requirement path this phase is mandatory: every changed requirement has scenarios,
including when Phase 2 proposed no automation. For a scenario that will not be automated,
record the reason, manual verification steps and expected result. Other paths follow their own QA checks in the parent workflow.

Scenario: use your scenario skill or tool, or write it by hand — it produces the
`[TS-XXXX]`/`[TC-XXXX]`-tagged scenario list Phase 4 implements
against. If Phase 2 flagged a security concern, fold the security QA scenarios into this same Gate 2 review pass (stored in their own `testScenario-{feature}-security.md` file per `skills/test-scenario/references/ts-design.md` §3).

Next to each scenario, state the public seam it will be tested at (the boundary — an API endpoint,
a public function, a UI element — not the internal steps behind it), or mark it manual with its
verification steps. Present the list and seams together.

**Approval Gate 2 applies here** — see § Approval Gates in `rules/ai-sdlc-workflow.md`: one approval covers
the scenario list and its seams; don't stub any test until then, and write no test at a seam not agreed. Show with it what the approval covers for the
run that follows (`skills/ai-sdlc/references/long-run.md`).

After Gate 2, update the existing `plan-<slug>.md` with the list, the agreed seams, any manual checks and the
approval record, and set **Scenarios approved**.

**Update `ai-sdlc-task-progress.md` now** — record approver, scope and timestamp for Approval Gate 2.

Test skeleton: stub the automated test(s) from the approved list at the agreed seams, before
Dev implements — failing/RED is expected and correct at this point.
Set **Ready for coding** only when the Phase 1 readiness checks also hold; no extra continuation
approval is needed. A manual-only plan needs no automated skeleton, but still needs recorded results in Phase 5.

**Framework pick — check what the project already uses first, never assume:**
1. Repo already has a test framework installed/configured → use that one, matching
   its existing conventions.
2. Nothing installed yet (genuinely greenfield) → a sensible default:
   Web UI/API → Playwright (`playwright-testing`, `rules/playwright/`); Mobile → Mobilewright (`playwright-testing`, `rules/playwright/mobile.md`). Say this is a
   default, not the only valid choice, and ask if the user wants something else
   before scaffolding it.
3. Still ambiguous → check repo signals (dependency manifests, build config, existing
   test folders) before asking the user.
- Every framework shares the same self-heal/reporting discipline (1-attempt heal,
  Impact Analysis tiers, Reflexion Log, Test Results format) →
  `skills/ai-sdlc/references/qa-automation-loop.md` — framework-agnostic,
  applies whichever framework was picked above.

**Update `ai-sdlc-task-progress.md` now** — mark each skeleton file `[ ]` (RED, not yet green) as it's stubbed (§ Incremental Update Rule, `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`).

**Optional cheap bug-find pass** on an existing suite or regression baseline (not the RED stubs): `rules/ai-sdlc/delegation.md` § Parallel worktree teams (post-scenario QA loop, writes `bug-report.md` for Phase 4).
