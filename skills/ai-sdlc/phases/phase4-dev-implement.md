# Phase 4 — Dev (implement to GREEN)

> Load when you start Phase 4. Parent: `rules/ai-sdlc-workflow.md`.


**If Phase 2's Existing Asset Scan classified anything `extend`, this is where the Reuse
Modification Retest actually executes**: read `skills/ai-sdlc/phases/phase2-reuse-retest.md` now and run it right after this task's own change passes, before
moving on. It was only decided in Phase 2; it runs here, not there.

Implement against the Phase 3 skeleton(s) until they pass, one vertical slice at a time,
with the unit-level loop below. If Phase 2 used a mock data layer for UI screens, switch it to the live backend (contract test) and remove the mock layer before marking the slice GREEN. If code structure gets cluttered, refactor toward deep
modules (small interface, real logic behind it) at the seams Phase 2/3 agreed, with tests green.

**Subagents:** one implementation subagent runs the loop below (`rules/ai-sdlc-workflow.md` § Roles and subagents); a split gives each part its file list and the interface it must meet. When running a parallel **1-worktree-per-agent** team (e.g., Worktree 1 implementing a feature while Worktree 2 tests a committed branch/baseline), read the primary repo's resolved `<resolved-plans>/<slug>/bug-report.md` if present and fix reported bugs against the agreed seams before marking the slice GREEN.

**Unit loop (red → green → refactor):**
1. Write one failing test for the next behaviour, through the public seam (not internals). Run it; see it fail for the right reason.
2. Write the least code that makes it pass. Run the suite.
3. Refactor with the suite green; no new behaviour in this step.
4. Repeat. Never write several tests ahead, and never mock the module under test.

Coding conventions come from the stack skill and `rules/coding.md` (`rules/ai-sdlc-workflow.md` § Core facts); this phase owns the
workflow shape (skeleton → GREEN), the stack skill does not replace it.

If Phase 2 flagged auth/permissions/sensitive-data/security concerns, this phase is where
that flag actually gets acted on: apply the secure-coding half of the `security` skill
(`skills/security/references/rules.md`) while implementing — don't let the Phase 2 flag sit unaddressed until a QA scenario happens to
catch it later.

**Two test tiers, paired not duplicate:** Phase 3's skeleton is QA's feature/E2E-level
scenario (the acceptance criteria). Phase 4 additionally owns unit-level tests for the
internal logic it writes — derived FROM the same business rules/edge cases QA already
spelled out in Phase 3's scenarios (boundary values, validation rules, error paths), not
invented separately — per the rule that non-trivial logic leaves one
runnable check behind and the unit loop above. Phase 5 verifies the QA scenario suite; it doesn't re-verify Phase 4's own unit
tests — those stay green as part of Phase 4's own Done-gate (`rules/ai-sdlc-workflow.md`
§ Verification evidence); valid passing results need not be run again.

**Update `ai-sdlc-task-progress.md` now** — mark each skeleton `[x]` as it actually goes
GREEN, not batched at the end (§ Incremental Update Rule, `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`).

**At GREEN, commit on the feature branch** (`feat:`/`fix:`; ask first when no approval covers commits) with the test evidence: the command,
the RED failure and the GREEN result, before Phase 5.
