# Phase 2 — Architect (Dev + QA combined)

> Load when you start Phase 2 (Requirement path, or a file separation plan on any path). Parent: `rules/ai-sdlc-workflow.md`.


Entry check (Requirement path): Phase 1 closed with stated scope and acceptance criteria in `plan-<slug>.md` (Draft). If missing, go back and do it first.

Read `PRODUCT.md`, `PROJECT_STRUCTURE.md`, `ARCHITECTURE.md`, and `DESIGN.md` when available. Size the design to the work.
On paths without a gate, record the file separation plan when adding or splitting files.
When a change adds or reshapes an interface between modules, sketch two designs that differ in where state lives and what callers see. Prefer the one with a single owner for every piece of state and the smallest interface. Record the rejected design and why in the plan.
On the Requirement path, gather design inputs for the mock before writing implementation design files.

**Two design subagents (Requirement path):** dispatch in parallel, each with the Phase 1 scope and acceptance criteria:
- **Dev:** file separation, structure, stack, API/data interfaces; runs the Existing Asset Scan (`phase2-existing-asset-scan.md`) and the Reuse Table (`phase2-reuse-table.md`).
- **QA:** failure modes, edge and boundary values (including concurrency, recovery, and data preservation), security/auth, testability, which externals need mocks (`dev-qa-handoff.md`); and the **NFRs** the release gate will check: a performance budget for each hot path (k6 thresholds, e.g. p95 latency and error rate at a stated load) and which surfaces need a pen test. None → say "no NFR" so the gate knows.

The main thread merges both sets of inputs into the plan and mock and lists each conflict and how it was decided. Logic and UX/UI paths: design it yourself. Combined with the old
pipeline's separate Dev/QA architecture split: decide here, in the same pass, **what
needs QA coverage and why** — not the scenarios themselves (that's Phase 3), just
which behaviors are worth a test at all. A design done in isolation from QA concerns
is how the old pipeline ended up with dev and QA designs that quietly diverged. The
concrete handoff conventions that make this work (data-testid map, test-environment
requirements, schema consistency) → `skills/ai-sdlc/references/dev-qa-handoff.md`.

## 1. Mock and Gate 1 (Requirement path)

Run a brief Architecture/API/DB feasibility check alongside the mock so Gate 1 approves both UX and technical feasibility. Classify technical readiness from observed evidence as one of: `Ready`, `Local prerequisite` (one parent task), `Cross-cutting prerequisite` (shared baseline/infra), `Technical change` (requires an ADR), or `Blocked dependency` (stop and name what blocks).
- **Existing FE stack:** on a prototype branch, build the screens directly on the real frontend stack behind one mock data layer served from `openapi.yaml` (no throwaway HTML mock double-build), plus a compact `Screen | Covers Req | States (empty/loading/error)` table in `plan-<slug>.md`.
- **Greenfield (no FE stack yet):** build an openable HTML mock at `$AODD_PLANS/<slug>/mock-<slug>.html` plus the `Screen | Covers Req | States` table in `plan-<slug>.md`. For non-UI work, show the flow, structure, and data shapes in HTML. Validate and open it as described in `skills/ai-sdlc/phases/phase1-interview.md` § HTML validity. Show the result, using an artifact tool when available, and print its absolute path and the quoted `open` or `xdg-open` command.

For UI work, also take screenshots at the smallest and largest supported widths (`skills/ai-sdlc/references/ui-check.md`) and look at both before
asking for approval: overflow, cut-off text, touch targets under 44px. Do not leave size checks to Phase 5.
Use real-shaped data and the project's real colors, not invented ones.
Show the Existing Asset Scan verdicts with it (`phase2-reuse-table.md`). Record the mock/prototype path and rewrite `## Checkpoint` in the progress file. Iterate until the user explicitly approves at Gate 1.
When `skills/ai-sdlc/references/long-run.md` § One stop or two says one stop, draft the Phase 3 scenario list before asking.
Gate 1 is this approval. Before approval, keep design inputs in the plan and mock (or prototype branch), and leave root living docs untouched.

## 2. Implementation design files (after Gate 1)

Record Gate 1 with the mock/prototype path, approver, scope, and timestamp. For new work, check `rules/coding/project-blueprint.md`, `skills/ai-sdlc/references/layering/principles.md`, and `rules/coding.md`, and record which parts apply. Look at other user projects for reuse only when asked.

**UI work after Gate 1 — finalize on the real stack** (one rule, no choosing between mock and prototype):
1. Choose the stack if the project has none (Greenfield).
2. Write `openapi.yaml` (in the repo's API docs folder, or `$AODD_PLANS/<slug>/` before one exists) for the endpoints
   the screens use, following `skills/ai-sdlc/references/api-contract.md` (contract first, shared error format), and list the `### Components & testIds` map (`rules/data-testid-mapping.md`).
3. Build or finalize the screens in the real frontend behind one mock data layer served from `openapi.yaml` (for example MSW with
   the spec's examples), locking the approved tokens from the first screen: YAML in `DESIGN.md`, then the code's tokens file (`rules/product-design.md` § DESIGN.md format). The first screen gets the same two screenshots before more screens are built.
4. Show only what differs from the approved mock and ask about those points; this is not a second full approval.
5. Write `<slug>-architecture.md`, `brief.md`, `DESIGN.md` (with the design evidence: mock/prototype path, screenshot paths per size, approver, date), and `ARCHITECTURE.md` from the agreed design and running screens.
Phase 4 swaps the mock layer for the real API against the same spec (contract test) and deletes the mock layer;
Phase 5 checks no import of it remains. A small change to an existing screen stays on the Design path.

For non-UI work, write `$AODD_PLANS/<slug>/<slug>-architecture.md` (affected files, separation plan, reuse table) and `brief.md` (goals, scope, acceptance criteria, decisions for the test-plan and implement phases).

With or without UI: a new or changed API writes `openapi.yaml`, and new or changed stored data writes `$AODD_PLANS/<slug>/db-schema.md` (formats: `skills/ai-sdlc/references/dev-qa-handoff.md` § Schema Consistency Check). Other work writes neither.

Record durable decisions in `PRODUCT.md`, `DESIGN.md` (UI only), `PROJECT_STRUCTURE.md`, and `ARCHITECTURE.md`, and make the Phase 2 commit(s) per `rules/ai-sdlc-workflow.md` § Documents before Phase 3.

## Closing Phase 2

Deep DDD work (bounded contexts, aggregates/events, sync-vs-async integration tradeoffs)
is model judgment applied directly here — there's no separate skill for it. Domain-term
discipline specifically (routing resolved terms into their owning doc per `rules/product-design.md`) →
`skills/ai-sdlc/references/dev-qa-handoff.md`'s Domain Language note.

Task breakdown: for multi-step tasks, slice the design and spec into vertical slices and
write them straight into `$AODD_PLANS/[FEATURE]/ai-sdlc-task-progress.md` (checkbox per
slice; see `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`). For a multi-session epic
too big for that, write a decision map first (open decisions, what blocks what).

If the feature touches auth, permissions, or sensitive data → flag it for a security review
here (the `security` skill), in this same pass (its own coverage decision, same reasoning as "what needs QA
coverage"), not discovered later during implementation. A core/load-sensitive API gets a
performance budget (the QA NFR line above), checked after Phase 5 confirms GREEN.

On the Requirement path, update `plan-<slug>.md` with the approved design, set **Design approved**, and show
Gate 2 (scenarios and test seams) as pending. This is not yet Ready for coding.

**Update `ai-sdlc-task-progress.md` now** — mark the implementation design ready, link its files,
log the vertical-slice task breakdown if multi-step, and rewrite `## Checkpoint`
(§ Incremental Update Rule, `skills/ai-sdlc/references/ai-sdlc-progress-spec.md`).
