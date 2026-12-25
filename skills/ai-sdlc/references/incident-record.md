# Incident Record — Blameless Post-Incident Writeup

## When to record

Record a verified fix when at least one holds:
- it reached a user, a release or production;
- it affected data, money or security (values lost, exposed, or stored, converted or mapped wrongly);
- the same fault happened before (check the index and `git log`, because skipped fixes are not in the index);
- the cause was hard to find (two or more ruled-out hypotheses or failed fixes), or the next person is likely to
  repeat the mistake.

Otherwise skip it and write one line, `incident: skipped (<why>)`, in the progress file, or in the final report when
there is none. The agent decides without asking; a user request for a record always wins.

| Case | Record? |
|---|---|
| Wrong data | A one-time typing slip: no. The system stored, converted or mapped it wrongly: yes |
| Wrong text | No, unless it misleads a decision (amount, unit, condition) |
| Wrong logic | Yes, unless it is small and a test caught it before delivery |
| Shared component not used | Not an incident: fix it, and add a guard when it repeats. No shared component exists yet: design work |
| Workflow not followed | A lesson in `## Retro` or the governing skill; an incident only when it caused harm listed above |

A small record keeps each section to a line or two; the cause and the fix are never omitted.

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
