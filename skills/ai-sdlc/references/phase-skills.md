# Phase entries

One step of the workflow on its own: `/ai-sdlc <phase> <slug>`, or a standalone skill (`/debug`, `/incident`, `/sdlc-review`).
`rules/ai-sdlc-workflow.md` is the single source of truth. If instructions disagree, the workflow takes precedence.

## Rules for every entry

- Use one feature slug and one active progress file,
  `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md`, across single-phase calls and the full
  run. Run `python3 hooks/_aodd_paths.py plans` from the project directory
  with the installed resolver to find the plans root, including any project override.
- Read that file first. Single-sitting work may have none: use the plan or final report instead; otherwise a writing phase can create it, using the same
  `skills/ai-sdlc/references/ai-sdlc-progress-spec.md` template as the full run.
  Update only the phase's own entries in place. The read-only `progress` and
  `sdlc-review` never create or update it. A review can run on a diff without a feature slug.
- Apply Triage and Paths before running an entry. A single-phase call never skips
  applicable gates or required Dev and QA steps. Logic begins with `/debug`
  for a bug or `implement` for other Logic changes.
- If a prerequisite is missing, say what is missing and which entry supplies it.
  The user can explicitly waive an entry prerequisite when the workflow allows it.
  Record explicit gate approvals at their named stops.
- Tick the phase's `## Phase status` line per the progress spec as each writing phase runs, or record it as skipped with its reason.
- On completion, tick the phase's completed tasks and always print the `Next:` line
  from the table when one applies, with a proposed skip reason when its input already exists. The caller can record or link a read-only review's findings,
  Coverage line, and revision in the same progress file for use at delivery.

## Entries

Paths beginning with `phases/` or `references/` are relative to `skills/ai-sdlc/`.

| Entry | File | Needs first | Leaves behind | Next |
|---|---|---|---|---|
| `interview` | `phases/phase1-interview.md` | None | Settled scope and acceptance criteria, Draft plan when required | `/ai-sdlc design` |
| `design` | `phases/phase2-architect-design.md` | Requirement settled, Draft plan with scope and acceptance criteria | Openable mock, Gate 1 approval, implementation design files | `/ai-sdlc test-plan` |
| `test-plan` | `phases/phase3-test-plan.md` | Gate 1 and Design approved on the Requirement path | Gate 2 approval of scenarios and boundaries, RED skeleton if applicable, Ready for coding | `/ai-sdlc implement` |
| `implement` | `phases/phase4-dev-implement.md` | Requirement: Gates 1–2 and Ready for coding. Logic: RED | Implemented slices and GREEN results | `/ai-sdlc quality` |
| `quality` | `phases/phase5-qa-verify.md` | Implementation tasks checked off | Verification results and evidence | `/sdlc-review` |
| `sdlc-review` | `references/review-coverage.md` | A diff exists | Findings and Coverage line | none |
| `deploy` | `skills/delivery-workflow/SKILL.md` | The three checks under Deploy below | Authorized delivery results | `delivery-workflow` |
| `debug` | `references/bug-hunt.md` | A symptom | Confirmed cause and RED regression test. After the verified fix, applies `incident-record.md` § When to record | `/ai-sdlc implement` |
| `incident` | `references/incident-record.md` | A fixed and verified failure | Incident record and its location | none |
| `progress` | `references/ai-sdlc-progress-spec.md` | None | Current phase, first open task, and applicable entry | from progress |

## Per phase

- **Interview:** settle the requirement, write the Draft `plan-<slug>.md` when the path requires a plan, rewrite `## Checkpoint`. If triage selects another path, name that path's entry.
- **Design:** build and show the mock first, and **stop at Gate 1** until the user approves (one stop for both gates: `references/long-run.md`). Only then write the implementation design files and mark the plan Design approved.
- **Test plan:** **stop at Gate 2** for explicit approval, then record the scenarios, the verification boundaries, and the skeleton or manual plan. Mark the plan Ready for coding only when the phase requirements are met.
- **Implement:** a bug starts from the RED test of `debug`; another Logic change establishes RED here. Tick tasks as they go GREEN. For a bug, the incident closeout in `skills/debug/SKILL.md` applies before reporting Done.
- **Quality:** also read `references/qa-automation-loop.md`. Record the tested source and inputs, actual results, and evidence. Tick only verification tasks that passed and keep an unfinished review task open. Print the review as next only when one is required (`rules/coding.md` § 7).

## Deploy

Check all three for the revision to deliver, in the progress file or, for single-sitting work, the plan or final report:

- `quality` passed with verification evidence.
- Where a review is required (`rules/coding.md` § 7): the latest `sdlc-review` has a Coverage line and no open 🔴 High or 🟡 Med finding.
- The path's applicable gates are explicitly approved and recorded.

If any check fails, stop: list what failed and which entry can produce the missing evidence, and do not call `delivery-workflow`.
When all pass, call it for the authorized delivery stages. A failed delivery gate stops publication. Record the actual outcome in the progress file.

## Progress

Read-only. Never report a plan as unfinished from `plans/INDEX.md` alone: open its progress file, since the index can be stale.

Report `## Checkpoint` (and `handoff.md` if present), then the `## Phase status` checklist with its artifact paths and skip reasons. On an older file
with the older status table or without the block, use recorded gates, artifacts, and completed tasks. Show the first `- [ ]` task and the next entry, or report completion when no
task or approval is open (apply `references/ai-sdlc-progress-spec.md` § Verification routing when verification evidence is partial, missing, or failing). Flag a fixed production or real failure
when neither an incident record nor a skip reason exists, and name `incident` even if no box is open for it.

If the file is absent, apply Triage and Paths: name `interview` for unsettled or Requirement work, `debug` for a bug, `implement` for a settled
non-bug Logic change, and the workflow's entry for any other path.
