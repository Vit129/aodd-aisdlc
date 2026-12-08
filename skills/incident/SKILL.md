---
name: incident
description: >
  Write a blameless incident record (cause and fix) after any bug or failure has been fixed and verified; every fix gets one except cosmetic ones (typo, wording, formatting). Use for "บันทึก incident", "สรุปเหตุการณ์", or a post-incident writeup with root-cause and validation evidence.
---

# Incident

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` first.
Use `skills/ai-sdlc/references/phase-skills.md`. Require a fixed failure with
validation evidence from `debug`, a resolved `deploy` failure, or the user.

Follow `skills/ai-sdlc/references/incident-record.md` for preconditions, format,
and destination. Record the incident location in the progress file and tick
its incident task when the record is complete.

No next skill.
