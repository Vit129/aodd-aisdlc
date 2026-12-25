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
the progress file's Phase status. Print `Next: /ai-sdlc implement <slug>` for the fix.

**Closeout after the fix passes:** once the fix is verified, apply `skills/ai-sdlc/references/incident-record.md` §
When to record in the same turn. When it says record, invoke `incident` yourself with the reproduction, root cause,
fix and validation evidence, without asking first; otherwise write the skip line. This applies without a progress file
too. When one exists, add an open `incident` line at RED and tick it when the record is written or skipped with its
reason. The fix is not Done until one of the two exists.
