---
name: debug
description: >
  Use when the user reports something not working, even without saying "bug": a symptom ("กดแล้วไม่…", "ไม่ขึ้น", "ไม่ทำงาน", "ทำไมมันไม่…", "ค้าง", "doesn't work"), a pasted error/log, a failing test or job, wrong output, a failure alert; also "บั๊ก", "พัง", "error", "fix this". Find the root cause before editing; first step of every fix. Not for feature requests (ai-sdlc).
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
a style-only tweak) are exempt. As soon as the fix is verified, invoke `incident` yourself in the
same turn with the reproduction, root cause, fix and validation evidence: do not ask first and do not
wait for the user to name it. This applies to single-sitting work without a progress file too. When a
progress file exists, add an open `incident` line at RED and tick it when the record is written. The
fix is not Done until the record exists.
