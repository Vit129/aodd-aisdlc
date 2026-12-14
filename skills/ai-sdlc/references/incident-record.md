# Incident Record — Blameless Post-Incident Writeup

Every fix gets one, whatever its size; only cosmetic fixes (a typo, wording, formatting, a style-only
tweak) are exempt. A small fix keeps each section to a line or two; the cause and the fix are never omitted.

Where to write it, first match wins:
1. The CEO names a destination (ticket, PR): use it.
2. Project memory exists (`$AODD_MEMORY`, first root): `$AODD_MEMORY/<project>/knowledge/incidents/<slug>.md`,
   so every agent and later session can find it across projects.
3. Otherwise: `docs/incidents/<slug>.md` in the repository. In a public repository, keep
   secrets, customer data and internal hostnames out of it.

## Index

Keep `incidents/INDEX.md` next to the records: one row per incident (date, slug, root cause in one line,
fix in one line, status `open` or `resolved`), plus a **Recurring patterns** table (pattern, count, slugs).
Read it before debugging; a pattern seen twice gets a guard or test, not a third fix.
Before the four preconditions are met, an unfinished fix may be listed as `open` with what was tried and
what was ruled out; the full record below waits for all four.

## Preconditions (refuse to draft without all four)

Do not draft an incident record until all four are present and verified:
1. **Reproduction:** how the failure was reproduced or observed.
2. **Root cause:** the verified underlying defect, not just the surface symptom.
3. **Fix:** the concrete change that resolved it.
4. **Validation:** real test or verification output after the fix.

If any of the four is missing, stop and name what is missing instead of filling gaps.

## Tone

Keep the record blameless: focus on systems, assumptions, missing checks, and interfaces,
never on who wrote or ran something.

## Required sections

```markdown
# Incident: <short title>

- **Date:** YYYY-MM-DD
- **Scope / Impact:** what failed and who/what was affected

## Root cause
The verified underlying cause.

## Mechanism
Step-by-step chain from trigger to failure, with file/symbol references.

## Fix
What changed and why it resolves the root cause.

## Validation
Commands run, tests added or updated, and honest coverage notes (state clearly what was
covered, what was mocked, and what was not tested).

## How it slipped through
Which test, review, invariant, or monitoring gap allowed the defect to reach runtime.

## Follow-ups
Concrete, owned actions to prevent recurrence (regression tests, guards, alerts, or docs).
```
