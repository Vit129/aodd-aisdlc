# Bug Hunt — Root-Cause Debugging Discipline

Load before diagnosing or proposing a fix for any bug or failing test.

## 1. Look before asking

If the symptom is unclear, first try to reproduce it and read the logs yourself. Ask the user only
when the expected behavior is unknown or you lack access or data, using the Phase 1 interview
(`skills/ai-sdlc/phases/phase1-interview.md`).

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

For a hang, a spinning process or a memory leak, capture a profile or heap snapshot from the live
process before theorising from source.

## 4. Ranked hypotheses and experiment ledger

List 3 to 5 ranked hypotheses for why the traced path fails. Among cheap tests, run the one that rules out the most first.
If it worked before, use `git bisect` (or halve the input or config).
Keep a short experiment ledger as you go:

| # | Hypothesis | Cheapest disproof | Result | Status |
|---|---|---|---|---|
| 1 | ... | ... | ... | ruled out / confirmed |

Never stack multiple speculative edits at once; test one variable per step.
When evidence rules out a hypothesis, revert the edits made for it before testing the next one.

- **Attack the premise (after 2 failed hypotheses or fix attempts on the same belief):** write down the single shared assumption both attempts depended on, and run one observation or test that would turn out differently if that assumption were false before starting a third try (GUI layout bugs still stop at 2 rounds per `rules/gui-fixes.md`).
- **After a third failed attempt:** stop, per the 3-strikes rule in `skills/ai-sdlc/references/course-check.md`.

## 5. Cross-check every clue before a fix

Write one line first: `Root cause: <X> because <Y>`, where Y is a mechanism you observed, not the symptom in other words ("it is undefined").
Without that line, these edits mark a symptom fix: a null guard where it crashed; a `catch` that hides the error; a type or lint suppression;
a retry, sleep or longer timeout; a skipped test, looser assertion or updated snapshot; a special case for the failing input.
When the real fix is out of scope, say so and call the patch a stopgap.

Before writing a fix, verify that your confirmed root cause explains every observed symptom,
log line, and caller in the blast radius.

**Fix the pattern, not the instance:** search the repository for other places with the same fault (same wrong call,
missing check or copied logic), not only callers of the broken function. List each hit as `same fault` or `cleared: <why>`.
Fix the same-fault hits in this change and test them; when one is out of scope or risky, report it with its file:line.
No other hit is a valid result: record the search used.

Then hand off to `/ai-sdlc implement` on the Logic path
(`rules/ai-sdlc-workflow.md`): write a failing regression test (RED), apply the minimal fix
(GREEN), confirm no other callers or invariants broke, repeat the original failing steps on the
surface where the bug was seen (screen, CLI, API), and, once the fix is verified, invoke `/incident`
when `incident-record.md` § When to record calls for it.
