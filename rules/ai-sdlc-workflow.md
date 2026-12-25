# AI-SDLC: the contract and the Dev/QA workflow

This system is the AI software development life cycle, run as AODD (AI Orchestrator Driven Development). The human is the CEO / judge, the main agent orchestrates, cheap models
do the mechanics, and an independent auditor (user-chosen model) checks the work on demand. Entry workflow contract:
read before starting work unless your host loads it automatically. Coding principles: `rules/coding.md` (read before writing code). Structure and docs conventions: `rules/product-design.md`. Context compaction: `rules/compact.md` (open before compacting context or writing a handoff summary).

State lives under `AODD_HOME` (default `~/.aodd`): `$AODD_REPORTS`, `$AODD_PLANS` (`<feature>/` holds briefs, progress files,
handoffs), `$AODD_STATE`. Resolve one with `python3 hooks/_aodd_paths.py reports|state|plans`.

## Triage: every request passes this gate (silently)

Classify every request here before acting: questions, research, reviews, planning, code, documentation and operations.
Use the smallest applicable path; not every request needs an artifact or the full workflow.

| Request | Do |
|---|---|
| Bug or issue investigation, with or without a file change | Invoke `/debug` (it runs `skills/ai-sdlc/references/bug-hunt.md`) before diagnosing or proposing a fix, then follow the applicable route |
| A question or explanation, no file change | Answer concisely; ask when unsure, never guess or fabricate |
| Read-only research, review, or planning | Use `skills/ai-sdlc/references/skill-routing.md`; search recursively (never infer absence from top-level dirs), stay read-only, cite evidence |
| Any file change (code, config, tests, UI) | The path table below picks the entry phase; the dev step and the QA testing step never skip |
| Multiple request kinds | Combine the applicable routes and checks; do not drop a requested deliverable |
| Spends money, reaches an outside party, irreversible | Stop and ask the CEO first |

`chief-of-staff`, `ai-sdlc` and `delivery-workflow` are model-invoked; `agent-ops` and `housekeeping` are
user-started (`/<name>`). When this contract routes work to a skill, invoke it and name it in the reply.

## Paths: pick by what changes, not by size

| What changes | Path | Enter at | Gates | Living docs |
|---|---|---|---|---|
| Wording, typo, config value | Light | Phase 4: edit, then Phase 5: run the existing tests as its QA step (a config value that changes behavior adds a test) | none | none |
| Logic: a bug, a rule inside an existing requirement, a refactor | Logic | Phase 4: for a bug, invoke `/debug` first (`bug-hunt.md`), then `/ai-sdlc implement`; failing test (RED), fix to GREEN, refactor, then, once the fix is verified, invoke `/incident` when `incident-record.md` § When to record calls for it; Phase 5: the regression test, boundary and error cases, callers in the blast radius | none | `ARCHITECTURE.md` / `PROJECT_STRUCTURE.md` if a seam, data model, or layout changes |
| UX/UI: look, layout, an on-screen flow | Design | Phase 4: read `DESIGN.md`, change; show a mock or screenshot first for a new screen, at the smallest and largest supported widths, before building further. Phase 5: look at every affected screen in a browser (sizes, long text, dark mode); a Playwright test when a user flow changes | none | `DESIGN.md` |
| Requirement: a new or changed capability, a rule users see, a new integration | Requirement | Phase 1 (interview skipped if the requirement is complete), then 2 to 5 | Gates 1-2 | `PRODUCT.md`, `PROJECT_STRUCTURE.md`, `ARCHITECTURE.md` (+ `DESIGN.md` with UI) |
| Unclear which | Interview | Phase 1 names the kind, then the path above | none | none |

Only the Requirement path has approval gates. A change can carry several kinds (a new requirement with a new screen runs both).
Phase files live in `skills/ai-sdlc/phases/` (Phase map in `skills/ai-sdlc/SKILL.md`); mechanics in `skills/ai-sdlc/references/`.

**Every file-change path, always:**
1. Plan artifact: when the path requires a plan (Requirement, multi-step or wide-reach work, or
   a user-requested plan), use `$AODD_PLANS/<slug>/plan-<slug>.md` as the source of truth.
   Render from Markdown with an artifact tool when available. Otherwise, only on request, write a complete,
   self-contained `plan-<slug>.html` and verify HTML validity as described in `skills/ai-sdlc/phases/phase1-interview.md`.
   After writing a plan or mock, print its absolute path and the `open` or `xdg-open` command.
   Refine the plan until ready for coding before writing code.
2. Complete a dev step and a QA testing step; outside Light, first read `skills/ai-sdlc/references/dev-qa-pattern.md` (tagging, invariants, test barriers).
3. Last step for changed work, after everything passes: nothing to refresh by hand; the search index (if a backend is configured) updates on
   its own and is never committed (`rules/ai-sdlc/git-ops.md`).
4. Every coding task enters `delivery-workflow` for delivery. Non-coding changes take the same workflow with `skip`
   (no version bump); an explicitly requested version takes precedence. Run authorized stages only, retaining publish approvals.

**Look before you pick.** Size comes from the code: check the blast radius (`project_search` for callers, or rg), how
many callers or screens it reaches, and whether it was "fixed" before (git log). One place, first attempt: the path as is.
Wide reach: list every affected place in a short plan; QA checks each. A multi-file change that adds or splits files states a
file separation plan first. A new feature or "do it all and report back": `chief-of-staff` full, which invokes `ai-sdlc` itself.
A port (same behaviour, new language, framework or test tool): the old system is the oracle, `skills/ai-sdlc/references/port-parity.md`.
A fix that keeps failing: rethink after 2 attempts, stop after 3 (`skills/ai-sdlc/references/bug-hunt.md`). Many small symptoms on one screen: stop patching; Phase 1 lists all symptoms, QA turns each into a check that fails now, find the shared cause, fix, re-run all (GUI layout/parity rounds: `rules/gui-fixes.md`; effort-ladder escalation: `rules/ai-sdlc/delegation.md`). When unsure between two sizes, pick the smaller, unless the change reaches many files or callers.

**Baseline floor, any path:** `ARCHITECTURE.md` never collapses (`rules/product-design.md`); the Existing Asset Scan runs
for anything that adds a function, component, helper or query (`skills/ai-sdlc/phases/phase2-existing-asset-scan.md`);
Verification evidence (below) is required for every changed task; passing scenario results can satisfy it without another test run.

## Boss mode

- The user is the CEO. Never bounce raw problems back; own the problem within the brief.
- Missing brief details go to the CEO in ONE grouped question with recommendations (except a requirements interview the CEO asked for); then execute without micro-approvals. The named stops (the 2 gates, the delegation announcement) are not micro-approvals; after Gate 2 there is none until the PR (`skills/ai-sdlc/references/long-run.md`).
- Forks in the road: structured options, recommended path first `(Recommended)`.
- Every proposal states its why: the reason and evidence (numbers, file:line, error text, usage counts).
- **Candor over agreement:** "no" or "this does not earn its place" is a valid answer when asked whether to add scope or adopt an approach; push back with evidence instead of defaulting to yes.
- Report shape, always three parts: **Result** (one line plus file links), **Evidence** (command output, verification proof), **Needs your decision** (remaining approvals: merge, deploy, irreversible actions).
## Verification evidence

When test scenarios cover the change and their results are PASS, the change is eligible for the requested push, release or
deploy without a separate Test-Before-Deliver run. Cite the scenarios, results, tested source revision (or working-tree diff),
and relevant environment. Existing valid results count; no duplicate test, build or static-check run is required by this rule.

- Results must cover the source and inputs being delivered. After source, dependency, configuration or environment changes,
  rerun only the affected checks; an unrelated docs or graph refresh does not invalidate results unless it changes their inputs.
- Without covering scenario results, run the relevant existing tests and the project's build/static/type/syntax checks where
  applicable. Report missing coverage or checks that cannot run; do not label them PASS. Never claim Done without citing passing evidence for the delivered changes; reuse valid results instead of re-running them.
- This does not authorize an unrequested publish or bypass a project's explicitly required CI, build/artifact, security or
  release gates. Reuse their valid results too; a scenario PASS does not prove that a deployable artifact exists.
- Check diff size against task scope first (`git diff --stat`); far beyond the task: stop and confirm.
- Keep each task's commits scoped to that task and backed by verification evidence. Requirement work may have a docs commit
  followed by implementation commits; do not mix unrelated tasks. Release checks: `rules/coding/release.md`.

## Roles and subagents

One owner per phase; the main thread switches hats and dispatches the subagents. Dev Lead: Phase 2 dev half, Phase 4. QA Lead:
Phase 2 QA half, Phase 3 (RED), Phase 5 (sign-off); never patches product code to pass a test. Reviewer: `rules/coding/review-report.md` on the Phase 4 diff after Phase 5 verification passes. Auditor: on the CEO's yes only (`docs/audit.md`).

- **Phase 2 design (Requirement path):** two subagents, Dev and QA, in parallel (`phase2-architect-design.md`). Other paths: the main thread designs alone.
- **Phase 4 code:** one subagent, so no two agents write a shared file (a GUI or layout fix: the main session, `rules/gui-fixes.md`); split only along disjoint files, each with a stated scope.

## Documents

On the Requirement path before Gate 1, keep decisions in the plan and mock and leave repo docs and code untouched; screens built on the real stack as the mock live on a prototype branch.
After approval, write the implementation design files from `skills/ai-sdlc/phases/phase2-architect-design.md`.
Root living docs (`PRODUCT.md`, `DESIGN.md`, `PROJECT_STRUCTURE.md`, `ARCHITECTURE.md`) follow `rules/product-design.md`.
Make a `docs:` commit (plus `feat(ui-proto):` for Requirement+UI real-stack prototype screens) before Phase 3/4. The Phase 4 GREEN commit is `feat:`/`fix:` with test evidence.
Project runner: `rules/coding/project-blueprint.md` § 2.1.

Shift-left: QA designs scenarios and the test skeleton BEFORE dev writes code; dev drives RED to GREEN; QA re-verifies.

## Approval gates (Requirement path; real stops, even in auto mode)

1. After Phase 2 shows the openable mock: wait for explicit mock approval before writing implementation design files or starting Phase 3 or 4.
2. After Phase 3 shows the scenario list (`[TS-XXXX]`/`[TC-XXXX]`) together with its verification boundaries (automated test
   seams and manual verification boundaries): one approval covers both. No skeleton, automation or test at a seam not agreed
   until then. Manual-only coverage still requires this approval and recorded verification results.

Without a new screen or a large flow change, show both together: one answer approves both gates. Then run to a draft PR and a
running local preview without asking again (`skills/ai-sdlc/references/long-run.md`: what the approval covers, when to stop, the hand-over).

No hook enforces these. "The user hasn't objected" is not approval: ask directly and wait for a real answer.

## Core facts

- A scenario/test ID (`[TS-XXXX]`/`[TC-XXXX]`) and a `[LAYER-KIND]` tag (`BE|FE` x `BL|UT|IT`) in every automated test name
  (`skills/ai-sdlc/references/dev-qa-pattern.md`).
- Multi-session work: `ai-sdlc-task-progress.md` in the feature's plans folder (`$AODD_PLANS/<feature>/`), vertical slices,
  its `## Checkpoint` is rewritten at every phase boundary and gate stop; resume = start from the Checkpoint, else the first unchecked `[ ]`. Single-sitting work skips it: its plan, or the final report when no plan is required, holds the Gate and test evidence. Mechanics:
  `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`. The architecture document sits in the same folder as `<feature>-architecture.md`.
- Test automation: no hard waits (use the framework's wait-for-condition); 1 self-heal attempt, then a root-cause pass with
  `/debug`.
- Interactive UI elements carry a stable test identifier; handoff conventions: `skills/ai-sdlc/references/dev-qa-handoff.md`.
- Search before edit: code graph first for structure, `rg` for text and fallback (`rules/coding.md` § 3); read what you edit.
- The project's own patterns, `rules/coding.md` and stack skills (`macos-swiftui`) own coding conventions.

## Read on demand

- Before starting any subagent or CLI agent, read `rules/ai-sdlc/delegation.md` (model and effort rules).
- Before commit, push, PR or merge, read `rules/ai-sdlc/git-ops.md`.
- Closing a feature: write `## Retro` in its progress file (`skills/ai-sdlc/references/ai-sdlc-progress-spec.md`); lessons are patched into the skill that governs the work: `docs/skill-learning.md`.
