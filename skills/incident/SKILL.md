---
name: incident
description: >
  Write a blameless incident record (cause and fix) for a fixed and verified failure that meets the recording criteria (reached users, affected data, money or security, repeated, or hard to find). Use for "บันทึก incident", "สรุปเหตุการณ์", or a post-incident writeup with root-cause and validation evidence.
---

# Incident

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` first when a progress file exists (single-sitting fixes skip it).
Use `skills/ai-sdlc/references/phase-skills.md`. Require a fixed failure with
validation evidence from `debug`, a resolved deploy failure, or the user.

Follow `skills/ai-sdlc/references/incident-record.md` for preconditions, format,
and destination. When a progress file exists, record the incident location in it and tick
the `incident` line in `## Phase status` when the record is complete.

No next skill.
