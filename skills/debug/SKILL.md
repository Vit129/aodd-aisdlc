---
name: debug
description: >
  Investigate a concrete bug or failed test before editing; the first step of every bug fix. Use for "หาบั๊ก", "แก้บั๊ก", "มีบั๊ก", "พัง", "error", "bug", "fix this bug", a failing test, a reproducible symptom, or a root cause on the AI-SDLC Logic path.
---

# Debug

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` first.
Use `skills/ai-sdlc/references/phase-skills.md`. There is no phase prerequisite.

Follow `skills/ai-sdlc/references/bug-hunt.md` through reproduction, confirmed root
cause, and the failing regression test (RED). Record that evidence and tick the `debug` line in
the progress file's Phase status. Print `Next: /implement <slug>` for the fix.

**Closeout after the fix passes:** every fix gets an incident record of its cause and
fix, not only production failures; only cosmetic fixes (a typo, wording, formatting,
a style-only tweak) are exempt. Update the same progress file with the fixed failure, validation
evidence, and an open `incident` line. Run `incident` with that evidence. Leave that task open
until its record exists so a later `progress` check can flag it.
