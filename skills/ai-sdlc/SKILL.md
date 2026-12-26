---
name: ai-sdlc
description: >
  Use when a request would add or change what software does, even unnamed: features, screens, endpoints, integrations, behaviour changes ("build/add/implement X", "ทำระบบ…", "เพิ่ม…", "อยากให้มัน…ได้"), cross-file refactors needing QA. Vague ideas: Phase 1 interview. Not for typo/config/one-line fixes or bugs (debug). Whole jobs across disciplines: chief-of-staff.
version: 1.2.0
---

# ai-sdlc

Read `rules/ai-sdlc-workflow.md` (installed under your Claude home, `~/.claude/rules/`) now and follow it phase by phase for this feature. Start each phase by naming it in the reply and opening its file from the Phase map below. Pull the
`references/*.md` files next to this SKILL.md only when the phase you are in points to them.

- Arguments: `<slug>` runs the workflow from the first open phase. `<phase> <slug>` runs only that entry, where `<phase>` is `interview`, `design`, `test-plan`, `implement`, `quality`, `deploy` or `progress`: first read `references/phase-skills.md` for what it needs, where it stops and what comes next. With a phase and no slug, use the one unfinished feature, or ask when there are several.
- Read and reuse `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md`; create it only when missing (never for `progress`)
  (`AODD_PLANS` defaults to `~/.aodd/plans`; `python3 hooks/_aodd_paths.py plans` prints the resolved dir). Use the template in `references/ai-sdlc-progress-spec.md` and
  share the same file between full runs and [single-phase calls](references/phase-skills.md).
- The 2 approval gates are real stops even in auto mode — the user opted in by invoking this. When they are one stop, and how the run continues after them: `references/long-run.md`.
- `aodd-hooks done-gate` tells the user once when that progress file still has `- [ ]` boxes at stop,
  so keep checkboxes current as you go, not at the end.
- Runs as `chief-of-staff` full: Phase 1 starts `plan-<slug>.md`. The applicable design and QA
  phases refine it through their approvals, with `brief.md` handed off per the phase guidance.
  Each phase dispatches to its team, and the run ends with the report in `rules/ai-sdlc-workflow.md` § Boss mode. Risky work: propose the audit (`docs/audit.md`).
- Which skill for which task: `references/skill-routing.md`.
- Resume and Phase status updates: `references/ai-sdlc-progress-spec.md` (§ Resume protocol, § Phase status).
- A phase is never silently skipped. When its input already exists (the user wrote the requirements, a Logic-path change needs no design), tick its Phase status line as `skipped (<reason and where the evidence is>)` and move on.
- End every phase with its `Next:` line (`Next: /ai-sdlc <phase> <slug>`, or `/sdlc-review`) plus a proposed skip reason when one applies. The user types that command, says "continue" / "ทำต่อ" (start it yourself), or says skip (record the reason). In a full run after Gate 2, start the next phase yourself.

## Phase map: load only the phase you are on

| Phase | File | Entry |
|---|---|---|
| 1 Interview | `skills/ai-sdlc/phases/phase1-interview.md` | `/ai-sdlc interview` |
| 2 Architect (Requirement path; any path that adds files) | `skills/ai-sdlc/phases/phase2-architect-design.md` | `/ai-sdlc design` |
| 2 Existing Asset Scan | `skills/ai-sdlc/phases/phase2-existing-asset-scan.md` | Phase sub-step |
| 2 Reuse table and Nth-occurrence rule | `skills/ai-sdlc/phases/phase2-reuse-table.md` | Phase sub-step |
| 2 Reuse modification retest | `skills/ai-sdlc/phases/phase2-reuse-retest.md` | Phase sub-step |
| 3 QA-Design | `skills/ai-sdlc/phases/phase3-test-plan.md` | `/ai-sdlc test-plan` |
| 4 Dev | `skills/ai-sdlc/phases/phase4-dev-implement.md` | `/ai-sdlc implement` |
| 5 QA-Verify | `skills/ai-sdlc/phases/phase5-qa-verify.md` | `/ai-sdlc quality` |

## Read before each phase (memory dir from the `memory` skill; open only matching sections)

| Before | Read first |
|---|---|
| Any phase / "continue" | this feature's progress file, resumed per its § Resume protocol (session start lists unfinished ones) |
| 1 Interview | `INDEX.md` → `knowledge/` notes for this domain; earlier plans of the same feature |
| 2 Architect | `PRODUCT.md` / `PROJECT_STRUCTURE.md` / `ARCHITECTURE.md`, `knowledge/` decision records, the governing skills' pitfalls |
| 3 QA design | `knowledge/` notes on known bugs in this area (each one gets a regression test) |
| 4 Dev / 5 Verify | the governing skills' pitfalls, `knowledge/` notes on known bugs |
