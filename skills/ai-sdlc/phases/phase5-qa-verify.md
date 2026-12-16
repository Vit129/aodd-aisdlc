# Phase 5 — QA-Verify (confirm GREEN)

> Load when you start Phase 5. Parent: `rules/ai-sdlc-workflow.md`.


Verify the full scenario suite from Phase 3 against the Phase 4 implementation, including
recorded manual results for scenarios approved without automation. Reuse existing PASS results
when they cover the delivered source and relevant inputs; run missing or invalidated checks only
(parent workflow § Verification evidence). Every automated
test still carries its `[TS-XXXX]`/`[TC-XXXX]` ID and obeys the core facts in `rules/ai-sdlc-workflow.md`. This phase
is verification only — no new scenarios get invented here; a genuinely missing case
found during verification goes back to Phase 3, it doesn't get patched in place.
Missing or empty test/E2E coverage is never N/A on its own (it needs a Gate 2-approved rationale and manual steps), and when an environment, device, or report is unavailable, keep the task `[ ]` open — never assume deferral or mark PASS.

**Test runs:** run and report as the runner's skill says (`skills/playwright-testing/references/workflow.md`
§ 3. Test Execution) and `skills/ai-sdlc/references/qa-automation-loop.md` § Test Results.

**No phantom PASS:** a scenario marked PASS needs a test file holding its `[TC-XXXX]`/`[TS-XXXX]` ID. The done-gate
hook checks this at session end (`DONE_GATE_PHANTOM=0` turns it off); a PASS with no matching test is a gap.

**Retired tests:** when a new test replaces an old scenario, record the old ID, the new ID and the reason in the
progress file, and delete the old test code in the same change.

**Doc sync:** the paired living doc changes with the code: UI → `DESIGN.md` (the done-gate hook flags UI edits
without it; `DONE_GATE_DOCSYNC=0` turns it off); seam, layer or data model → `ARCHITECTURE.md`; user-visible rule or
business number → `PRODUCT.md` (these two need judgment, so read `git diff`). Blocked → add
`- [ ] docs: <what changed in code>` to the progress file instead of skipping it.

**UI and auth checks:** UI work also gets the `uxui-designer` audit (WCAG AA included). If Phase 2 used an `openapi.yaml` mock data layer, verify no import of it remains in shipped code.
Features with auth also run the access checks in `skills/security/references/rules.md` (401/403, no IDOR).

After Phase 5 verification passes, invoke `/sdlc-review` on the full diff (using `skills/ai-sdlc/references/review-coverage.md`, `rules/coding/review-report.md`, and the matching domain checklist), checking two axes:
- **Standards Axis**: conforms to the project's coding standards
- **Spec Axis**: faithfully implements the originating spec produced in Phase 1

**UI and flow evidence:** a change that touches a UI or a user flow attaches a screenshot or video of the affected screens (for example `playwright-cli` video or screenshot) to the verification record or PR, not text alone.

**Traceability table** (before sign-off, in the progress file): one row per Phase 1 requirement and Phase 2 NFR → the test(s) that cover it → result. A requirement with no test is a gap: add the test or record why not. The auditor checks against this table.

**Release or deploy after this feature:** satisfy the release gate in `rules/coding/release.md`
(security/pen test, performance, audit, version + changelog), reusing valid results without a separate Test-Before-Deliver run.

**Update `ai-sdlc-task-progress.md` now.** Record the verification results and leave the pre-merge
review task open until its result is recorded. Mark the feature Done once all applicable tasks pass;
the update rule is in `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`.
