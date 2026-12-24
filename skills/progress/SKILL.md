---
name: progress
description: >
  Read a feature's existing AI-SDLC progress and report its current phase, first unfinished task, and next entry. Use for "ถึงไหนแล้ว", "สถานะงาน", or where to resume a feature. Use ai-sdlc when asked to execute the full workflow.
disable-model-invocation: true
---

# Progress

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` for the feature slug using
`skills/ai-sdlc/references/phase-skills.md` and
`skills/ai-sdlc/references/ai-sdlc-progress-spec.md`. This skill is read-only.
Never report a plan as unfinished from `plans/INDEX.md` alone: open its `ai-sdlc-task-progress.md` first; the index can be stale.

Report `## Checkpoint` (and `handoff.md` if present), plus the `## Phase status` checklist with its artifact paths and skip reasons. On older progress files
with the older status table or without the block, use recorded gates, artifacts, and completed tasks. Show the first `- [ ]` task and the next skill, or report completion when there
are no outstanding tasks or approvals (apply `§ Verification routing` in `ai-sdlc-progress-spec.md` when verification evidence is partial, missing, or failing). Flag a fixed production or real failure
whose incident record is missing, and name `incident` even if no box is open for it.

If the file is absent, apply Triage and Paths in the workflow. Name `sdlc-interview` for
unsettled or Requirement work, `debug` for a bug, or `implement` for a settled
non-bug Logic change. For other paths, report the applicable workflow entry.
Print the selected next skill as `Next: /<next-skill> <slug>`.
