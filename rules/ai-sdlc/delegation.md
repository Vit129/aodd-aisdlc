# Delegation: who does what, at which effort

Read this before starting any subagent, `claude -p`, `codex exec` or `agy -p` run. Vendor syntax (how an effort level is set)
is in `rules/effort/claude-code.md`, `rules/effort/codex.md` and `rules/effort/agy.md`; read the file of the tool you dispatch to.

## Tiers (customizable)

This file names roles, not models: `big` (plans, writes the brief, reviews, optional advisor), `middle` (writes code), `small` (reads, searches, runs commands and tests). Which model fills each tier, and the start effort per kind of work, is set per tool in `rules/effort/models.json` (vendor syntax stays in `rules/effort/<tool>.md`). Change that file, not this one, to use other models or vendors; a personal override (one tier, one kind of work) goes in your own workspace rules.

## Model split: plan and brief big, code middle, read/search/run small (mandatory)

The model per tool and the start effort come from `rules/effort/models.json` (work kinds `command` and `read`); the table names only tier and effort.

Every delegated task runs this pipeline. Approval follows **Announce, then run** below: a yes on the first run of a plan, none for later runs in the same plan.

| Step | Who | Does |
|---|---|---|
| 1. Plan & brief | big tier (main session) | plans goal, approach, architecture, files in scope, acceptance checks, and writes the step-by-step brief: phase/step, allowed files, exact edits, commands, checks, "stop and report one blocker" |
| 2. Code | middle tier | writes code from the brief within allowed files (start effort per `rules/effort/models.json` for general vs multi-file/complex coding); reports files created/changed/deleted (or none), check output, and deviations/blockers |
| Read, search, lookup, research, summaries | small tier, effort medium | returns facts + paths (effort high when spanning many files or needing interpretation); in parallel when independent, ≤9 items per batch |
| Run commands and tests: build, test, lint, install, git/ops, release, deploy, migrations, health checks, long-running processes such as dev servers (`make start`, `npm start`) | small tier, effort low | always when delegated or when it is a long or multi-step run (build, full test suite, release, deploy, dev server); main runs a single short non-git command itself (§ Cheap-model delegation); reports pass/fail + output excerpt, and on a failure the excerpt only, never a diagnosis; in parallel when independent, ≤9 items per batch; publish/irreversible steps still need the CEO's approval first |
| Review | big tier | main reviews every diff and every piece of verification evidence before anything is reported; extra review by another model is optional, user-requested, and may use any model including the same one (`docs/audit.md`) |

- **Brief writer:** a brief names every reference by path (and its writer has read it), states what the user will see, restates every required format in full (never "as before"), states removals as greppable outcomes ("no `X` in these files"), checks real data for shapes and values before writing tests, and pins any baseline to the base commit, never a live checkout; browser checks run on copied data with cloud sync off, never on the user's live origin.
- **Research/audit briefs:** instruct the worker to scan the full directory tree recursively (including nested subdirectories; never report absence from a shallow listing) and stay report-only unless edits were explicitly requested.
- **Announce, then run.** Before any step starts, tell the user which model does what (model, effort, number of runs); nothing runs before that line is shown. Wait for a yes on the first run of a plan (a Gate 2 approval that lists the runs is that yes); later runs in the same plan are announced but need no new yes. Ask again to add runs or raise effort outside the plan. Exception: the one reviewer of a `/sdlc-review` is announced but needs no yes.
- Requirement-path design still uses 2 subagents in parallel (Dev view + QA view, `rules/ai-sdlc-workflow.md`); their merged
  plan is step 1, then step 2 applies.

## Parallel worktree teams (1 worktree per agent)

- **Small-task guard:** skip parallel worktrees for 1–2 file tasks or tightly coupled sequential edits (worktree setup, cold reads, and merge reconciliation cost more tokens than one executor). Fan out only for **`>= 3` disjoint files** across non-overlapping ownership sets, or clearly independent streams (e.g., Feature Dev + a slow E2E/regression QA suite).
- **Disjoint ownership & single-writer files:** freeze and commit shared interfaces/seams/schemas on the base branch before branching. Record an explicit `Allowed files` manifest per worktree in each brief and `<resolved-plans>/<slug>/handoff.md`. Leave shared barrels/manifests/registries (`Package.swift`, `Cargo.toml`, `index.ts`, `mod.rs`, `CHANGELOG.md`) owned by the main session post-merge, never edited in parallel.
- **Worktree visibility & sync:** linked worktrees share `.git` objects and `refs/heads/*`, not uncommitted edits or staging index.
  1. Worktree 1 makes a checkpoint commit (`feat/<slug>`) and records `<branch>@<short-sha>` in `<resolved-plans>/<slug>/handoff.md`.
  2. Worktree 2 verifies a clean working tree (`git status --porcelain`), runs `git fetch` if remote-backed, and syncs via `git rebase feat/<slug>` (or `merge --ff-only` / `checkout --detach` for read-only test runners).
  3. Worktree 2 logs the tested `git rev-parse --short HEAD` in `<resolved-plans>/<slug>/bug-report.md`.
  4. After the branch merges, remove its worktree and merged branch (dry run first; never a dirty or unmerged one), then re-run the installer/sync so delegated agents (e.g. agy's copy) get the merged rules.
- **Overlap check before any hand-off (planned team or ad hoc):** list files touched by other open worktrees (`git worktree list`, then per worktree `git -C <wt> diff --name-only origin/main...` plus `git -C <wt> status --porcelain`). If they overlap the new task's files, run the task after that branch merges, not in parallel.
- **Plan path & sequential integration:** pass the primary repo's resolved `<resolved-plans>/<slug>/` path in subagent briefs (both `hooks/_aodd_paths.py` and `aodd-hooks paths` resolve linked worktrees back to the primary repo name). Before merging, run an overlap/dry-run merge check, merge branches sequentially, and run a full post-merge build + test check on the integrated tree.
- Workers that must talk to each other mid-task: read `rules/ai-sdlc/team-mode.md`.
- **Post-scenario cheap QA/bug-find loop (token-saving default):** after Phase 3 scenarios exist (targeting existing suites/regressions, excluding unimplemented RED stubs), announce the run (§ Model split) and assign one `small`-tier worker (start effort from `rules/effort/models.json`, § Effort ladder) in its own worktree to run tests, find bugs, and write a concise `bug-report.md` (failing ID, repro, `file:line`, error excerpt — delete/archive on closeout) for Phase 4 Dev to fix (QA never patches product code to pass a test). Fan out multiple `small`-tier runners only across **disjoint test suites, each in its own worktree** (never duplicate models on the same suite), and cap at 1 report-fix cycle before escalating to Dev/main.
- If the CEO explicitly names a specific model or tier (e.g. the small tier) as the implementer, honor that assignment for the
  requested implementation work (code, tests, rules, docs, configuration or other artifacts).
  The task still passes AODD triage, gets a bounded brief and acceptance checks, and the main
  session reviews the diff and verification evidence. This assignment does not authorize
  unrelated work or publish/irreversible actions.

## Cheap-model delegation

Read, search and run commands/tests with the small tier, write code with the middle tier, plan/brief/review with the big tier; consult the `advisor` (big tier) only when the user asks or approves a suggestion.

| Work | 1. Do it | 2. Check it |
|---|---|---|
| Read, search, lookup, research, file/log sweeps | small tier returns facts + paths, no dumps | middle or big tier reads the cited files itself before building on it |
| Code lookup (`project_search` or rg) | small tier returns file paths + edges | the editing or reviewing tier reads in full every file it will edit or judge |
| Run an approved build / test / deploy, verify a page | small tier reports pass/fail + output excerpt | big tier re-checks the excerpt against the brief |
| Write or change code | middle tier, from the big tier's brief | main reviews every diff |
| Debug, plan, brief, read a worker's diff | big tier (main session) | main |
| `/sdlc-review` | one fresh big-tier reviewer (`skills/sdlc-review/references/reviewer.md`) | main checks every finding |

A small-tier result is input, not a conclusion. The advisor (big tier only, never middle/small) gives an opinion only and does no work; call it only when the user asks or approves a suggestion. Pass a curated brief: decision, options, constraints, evidence; it sees none of the conversation. At most two advisor calls per task, then tell the user.

- Do it yourself when the job is one short command, one lookup, or a file main must read anyway: a helper re-reads cold.
- Data over ~300 lines or 40KB (ingest, scrape, dump) goes to a small-tier subagent or a local script that prints a short summary.
- The subagent sees none of this conversation: pass the facts it needs. `aodd-hooks delegation-nudge` reminds after 8 lookups in a row.
- Fix round, retry or follow-up: start a fresh subagent with the original brief, later directives, the previous report and the branch. Resume the old one only when it holds state that is costly to move (uncommitted work, a live process).
- A background CLI agent gets `</dev/null` (`docs/codex.md`); check within a few minutes that it works.

## Effort ladder

Five levels, shared by every vendor: `low` < `medium` < `high` < `xhigh` < `max`.

- **Start at the effort in `rules/effort/models.json`** for that work type, unless the ticket's `Effort:` line says otherwise.
- **Escalate one step at a time:** 3 consecutive unsuccessful attempts to solve the same diagnosed problem raise one step,
  `low` → `medium` → `high`. Count only attempts where the agent could change the outcome through its reasoning or implementation.
  Expected RED tests, unavailable dependencies/services, environment failures and missing permissions do not count; resolve or
  report those blockers instead. Still failing at `high`: stop and tell the user. No vendor switching.
- `xhigh` and `max` run only when a ticket says so.
- A passing check returns the task to its starting level.

## Model escalation (proposal, not active)

Status: proposal. It stays inactive until the CEO confirms the thresholds and the per-ticket budget below, and a bake-off
(see Bake-off) supports it. Until then the Model split table and the effort ladder above apply unchanged.

The model does not judge its own difficulty. Escalation runs on external signals only: check results, diff scope, review
verdicts and token use. Each ticket starts at its Model split tier and the start effort in `rules/effort/models.json`.

Tier order: small → middle → big (advisor only). Escalate one tier when, on the same diagnosed problem:

1. A required check still fails after 3 consecutive attempts at `high` effort on the current tier.
2. The diff touches a file outside the brief's scope, or the main review rejects the diff twice.
3. The ticket's token budget is more than 50% spent with no passing check.

Rules for escalation:

- What does not count on the effort ladder (expected RED, environment, permissions) never triggers escalation.
- The middle tier fixes from the failing check output; it does not re-plan. Re-planning stays with the big tier.
- The big tier is reached through the advisor (call limit: Cheap-model delegation). If it still fails, stop and report to the user.
- Each ticket records its tier path, effort per attempt, attempt count, pass or fail and total tokens, so the bake-off can measure the rule.
- Ticket token budget: `[CEO to set]`. A ticket that reaches its budget stops and reports, whatever its tier.

## Bake-off: a tier or family change is measured, not guessed

This applies when a work type moves to another tier, a tier moves to another model family, or a default effort changes. It does not apply to a newer version within the family already in use: that version is taken automatically at the same effort (`rules/effort/agy.md`), and a new or missing family is the user's choice, not a bake-off. Before such a change: pick 3-5 past tickets with known outcomes from `$AODD_PLANS`, run each
candidate on them, record pass rate, rework rounds, tokens and cost. Choose the higher pass rate when costs are within 20%
(a proposal, needs CEO confirmation); on equal pass rates choose the cheaper. Until a bake-off exists, keep the table default.

A project's own workflow may refine the Model split.
