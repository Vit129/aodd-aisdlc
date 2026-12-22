# Bug Hunt — Root-Cause Debugging Discipline

Load before diagnosing or proposing a fix for any bug or failing test.

## 1. Clarify before guessing

If the symptom, expected behavior, environment, or reproduction steps are unclear, stop and
ask the user using the Phase 1 interview (`skills/ai-sdlc/phases/phase1-interview.md`),
one question at a time, before forming any hypothesis.

## 2. Reproduce first

- Read `incidents/INDEX.md` first (`skills/ai-sdlc/references/incident-record.md` § Index) so recurring issues are guarded or tested rather than patched repeatedly.
- Run the failing case yourself and capture the exact error, exit code, or wrong output.
- **Flaky failure:** increase the reproduction rate first (repeat runs, isolate timing, seed
  randomness, or strip unrelated setup) until it fails reliably enough to test a hypothesis.
- **No reproduction:** stop and ask the user for missing environment details, logs, or steps
  rather than guessing at a fix.

## 3. Trace the fail path

Follow the actual execution from the entry point to the failure. Prefer direct observation in
this order:
1. **Debugger** (breakpoints, stack frames, live variable inspection).
2. **Source trace** (read callers, callees, state mutations, and config in the actual path).
3. **Tagged instrumentation** (temporary, clearly tagged logs removed before finishing).

## 4. Ranked hypotheses and experiment ledger

List 3 to 5 ranked hypotheses for why the traced path fails. Test the cheapest disproof first.
Keep a short experiment ledger as you go:

| # | Hypothesis | Cheapest disproof | Result | Status |
|---|---|---|---|---|
| 1 | ... | ... | ... | ruled out / confirmed |

Never stack multiple speculative edits at once; test one variable per step.
When evidence rules out a hypothesis, revert the edits made for it before testing the next one.

- **Attack the premise (after 2 failed hypotheses or fix attempts on the same belief):** write down the single shared assumption both attempts depended on, and run one observation or test that would turn out differently if that assumption were false before starting a third try (GUI layout bugs still stop at 2 rounds per `rules/gui-fixes.md`).

## 5. Cross-check every clue before a fix

Write one line first: `Root cause: <X> because <Y>`, where Y is a mechanism you observed, not the symptom in other words ("it is undefined").
Without that line, these edits mark a symptom fix: a null guard where it crashed; a `catch` that hides the error; a type or lint suppression;
a retry, sleep or longer timeout; a skipped test, looser assertion or updated snapshot; a special case for the failing input.
When the real fix is out of scope, say so and call the patch a stopgap.

Before writing a fix, verify that your confirmed root cause explains every observed symptom,
log line, and caller in the blast radius. Then hand off to `/implement` on the Logic path
(`rules/ai-sdlc-workflow.md`): write a failing regression test (RED), apply the minimal fix
(GREEN), confirm no other callers or invariants broke, and invoke `/incident` once the fix is
verified (exempting cosmetic fixes only).
