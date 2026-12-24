---
name: implement
description: >
  Run AI-SDLC Phase 4 implementation for a feature with a ready plan or a Logic change entering TDD. Use when asked to implement an agreed slice or "ลงมือเขียนโค้ดตาม plan".
disable-model-invocation: true
---

# Implement

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` (single-sitting work: the plan, if any) first.
Use `skills/ai-sdlc/references/phase-skills.md`. Require Gates 1–2 recorded and Ready
for coding from `design` and `test-plan` on the Requirement path. On the Logic
path, start with the RED test from `debug` for a bug, or establish RED at this entry
for a non-bug Logic change.

Follow `skills/ai-sdlc/phases/phase4-dev-implement.md` and tick implementation
tasks as they go GREEN. For a bug from `debug`, the incident closeout in `skills/debug/SKILL.md` applies before
reporting Done.

Print `Next: /quality <slug>`.
