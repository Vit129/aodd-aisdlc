# Phase 5 — QA-Verify (confirm GREEN)

> Load when you start Phase 5. Parent: `rules/ai-sdlc-workflow.md`.


Verify the full scenario suite from Phase 3 against the Phase 4 implementation, including
recorded manual results for scenarios approved without automation. Reuse existing PASS results
when they cover the delivered source and relevant inputs; run missing or invalidated checks only
(parent workflow § Verification evidence). Every automated
test still carries its `[TS-XXXX]`/`[TC-XXXX]` ID and obeys the core facts in `rules/ai-sdlc-workflow.md`. This phase is verification only — no new scenarios get invented here; route missing cases, failures, empty coverage, or unavailable environments by `skills/ai-sdlc/references/ai-sdlc-progress-spec.md` § Verification routing.

**Environment check (before the first run against a running app or shared environment):** confirm four things and record them with the results:
1. URL and environment are the intended ones.
2. The build or version contains the change under test.
3. Login works with the role the scenario needs.
4. The test data exists and is in the expected state.

If one is not ready, do not run the scenarios that need it: record them as `BLOCKED: <what is missing>`, never FAIL or PASS. A check nobody can answer is `NOT VERIFIED: <why>`; the run may go on, and the result says so.

**Test runs:** run and report as the runner's skill says (`skills/playwright-testing/references/workflow.md`
§ 3. Test Execution) and `skills/ai-sdlc/references/qa-automation-loop.md` § Test Results.

**No phantom PASS:** a scenario marked PASS needs a test file holding its `[TC-XXXX]`/`[TS-XXXX]` ID and a recorded
run in which that ID passed: the command, the result and the tested revision (`qa-automation-loop.md` § Test Results).
A skipped or unexecuted test is never PASS. The done-gate hook notes both gaps at session end (`DONE_GATE_PHANTOM=0`
turns it off); it only sees that a run was recorded, so the reviewer still checks that the record is true.

**Real app check:** when a user flow, an API or a CLI changed, passing tests are not enough. Drive at least the main
changed path on the running app with `app-verification` and record its verdict and evidence with the results. A valid
result on the same source and environment counts, and so does a scenario that already drives the real app without
mocks. Anything but `VERIFIED` keeps the task open; if the app cannot run, record `BLOCKED: <what is missing>`.

**Retired tests:** when a new test replaces an old scenario, record the old ID, the new ID and the reason in the
progress file, and delete the old test code in the same change.

**Doc sync:** the paired living doc changes with the code: UI → `DESIGN.md` (the done-gate hook flags UI edits
without it; `DONE_GATE_DOCSYNC=0` turns it off); folder tree, entry points or test paths → `PROJECT_STRUCTURE.md`; seam, layer, data model or testing invariants → `ARCHITECTURE.md`; user-visible rule or business number → `PRODUCT.md` (read `git diff` to check). Blocked → add
`- [ ] docs: <what changed in code>` to the progress file instead of skipping it.

**UI and auth checks:** UI work also gets the check in `skills/ai-sdlc/references/ui-check.md` (WCAG AA included). If Phase 2 used an `openapi.yaml` mock data layer, verify no import of it remains in shipped code.
Features with auth also run the access checks in `skills/security/references/rules.md` (401/403, no IDOR).

After Phase 5 verification passes, for work that needs a review (`rules/coding.md` § 7), invoke `/sdlc-review` on the full diff (using `skills/ai-sdlc/references/review-coverage.md`, `rules/coding/review-report.md`, and the matching domain checklist), checking two axes:
- **Standards Axis**: conforms to the project's coding standards
- **Spec Axis**: faithfully implements the originating spec produced in Phase 1 and the design approved at Gate 1 (`rules/coding/review-report.md` step 1, **Approved design**)

**UI and flow evidence:** a change that touches a UI or a user flow attaches a screenshot or video of the affected screens (for example `playwright-cli` video or screenshot) to the verification record or PR, not text alone.

**Traceability table** (before sign-off, in the progress file): one row per Phase 1 requirement and Phase 2 NFR → the test(s) that cover it → result. A requirement with no test is a gap: add the test or record why not. The auditor checks against this table.

**Hand over:** after the review, open the draft PR and leave a running preview for the user
(`skills/ai-sdlc/references/long-run.md` § Hand over).

**Release or deploy after this feature:** satisfy the release gate in `rules/coding/release.md`
(security, performance, version + changelog; an audit only when the user approves one), reusing valid results without a separate Test-Before-Deliver run.

**Update `ai-sdlc-task-progress.md` now.** Record the verification results and leave the pre-merge
review task open until its result is recorded. Mark the feature Done once all applicable tasks pass;
the update rule is in `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`.
