# Skill Routing Table

Read when running `/ai-sdlc` or when unsure which skill fits. Everything outside this repo
(the `agy`/`codex` plugins) is optional: install the companion plugins listed in the README for the full set, otherwise
do the step directly.

Every request first passes the triage in `rules/ai-sdlc-workflow.md`; a route here selects
the handling skill after triage, not a bypass around it.

| Task signal | Route to |
|---|---|
| New feature / non-trivial refactor / bug fix, unclear scope | `ai-sdlc` skill (`/ai-sdlc`): the full phase spine with its 2 approval gates, then a long run to a PR and preview (`references/long-run.md`) |
| Epic too big for one session / complex unknowns | Chart the decision map directly as a written doc |
| Codebase / ecosystem investigation | small-tier subagent(s) return facts + sources; the big model reads what it relies on |
| Exploratory spike / feasibility check | Throwaway spike in `.tmp/` or a scratch branch, deleted after it answers the question |
| Deep interview / stress-test an idea or plan | `/ai-sdlc interview` for a single feature step |
| Structured spec needed | Write it directly as a short markdown doc |
| Domain language / terminology | `references/dev-qa-handoff.md` § Domain Language |
| Interface & seam design (deep modules, adapters) | `/ai-sdlc design` for Phase 2 architecture. UI quality: `references/ui-check.md` |
| Project / feature architecture plan | `/ai-sdlc design`, following the timing and artifact paths in `skills/ai-sdlc/phases/phase2-architect-design.md` |
| Ticket slicing | Write vertical slices directly into `$AODD_PLANS/[feature]/ai-sdlc-task-progress.md` |
| Feature scenarios and verification boundaries | `/ai-sdlc test-plan` for Phase 3 |
| QA test skeletons (RED, shift-left) | `test-scenario` (scenario design), then `playwright-testing` (web, API and mobile); name testids per `rules/data-testid-mapping.md` |
| Stack coding conventions | the project's own patterns and always `rules/coding.md`; API and tables: `references/api-contract.md`; UI: `references/ui-check.md`; Mac apps: `macos-swiftui` |
| Project folder structure / scaffolding | `project-blueprint` skill and `rules/coding/project-blueprint.md`; `PRODUCT.md`/`DESIGN.md`/`PROJECT_STRUCTURE.md`/`ARCHITECTURE.md` per `rules/product-design.md` |
| Load, performance, or benchmark test | `performance-testing` |
| UI layout bug or visual-parity refactor | `rules/gui-fixes.md` |
| Delete / overwrite / bulk cleanup; branch deletion, PR pushes | `destructive-ops-verify`; `git-safety` |
| TDD implementation | `/ai-sdlc implement` (`skills/ai-sdlc/phases/phase4-dev-implement.md`) |
| Security concern (auth, permissions, user input, secrets) | `security` skill: secure-coding half in Phase 4, QA half in Phase 3 |
| Hard technical decision, no clear answer | The `advisor` agent with a curated brief (decision, options, constraints) |
| Bounded subtask: search files, read/summarize logs, classify, extract facts, run build/test/lint, git/ops mechanics | small-tier subagents, several in parallel; the big model plans and judges. See `rules/ai-sdlc/delegation.md` |
| Read/map code ("where is X", "who calls Y") | `project_search` first, rg as the fallback, then a small-tier subagent for broad sweeps; the big model reads every file it will edit itself |
| Verify an implemented feature | `/ai-sdlc quality` for Phase 5 |
| Prove a claim on the running app; create or refresh a project's `verify-<app>` skill | `app-verification` |
| Review a diff, workspace or PR | `/sdlc-review`, with project standards and the originating spec |
| Review a plan or design without a diff | Use `rules/coding/review-report.md` with the originating spec and project standards |
| Check feature status or where to resume | `/ai-sdlc progress` |
| Deploy a feature after QA and review | `/ai-sdlc deploy` for the entry checks, then `delivery-workflow` for delivery stages |
| Session handoff to another agent/session | Write `$AODD_PLANS/[FEATURE]/handoff.md` (sibling of, not the same file as, `ai-sdlc-task-progress.md`; format in `references/ai-sdlc-progress-spec.md` § Resume protocol) |
| Bug or issue investigation | `/debug` before proposing or applying a fix |
| Port, rewrite or test-suite migration that keeps behaviour | `references/port-parity.md`: differential harness against the old system, first divergence, fingerprinted bug classes, human-approved cutover |
| Looping or context nearly full | `skills/ai-sdlc/references/course-check.md` (writes `$AODD_PLANS/[FEATURE]/handoff.md` per `references/ai-sdlc-progress-spec.md` § Resume protocol) |
| Lessons from the current session | `/reflect` (user-invoked) |
| Post-incident RCA | `/incident` after a verified fix |
| Independent audit of a "Done" claim | on the CEO's yes, `python3 scripts/audit.py --confirmed` (never a worker-briefed subagent) |
| Cross-provider second opinion or stuck investigation | The `agy` / `codex` Claude Code plugins if installed; brief with a curated summary, not the raw transcript |
