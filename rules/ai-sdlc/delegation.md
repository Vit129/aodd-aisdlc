# Delegation: who does what, at which effort

Read this before starting any subagent, `claude -p`, `codex exec` or `agy -p` run. Vendor syntax (how an effort level is set)
is in `rules/effort/claude-code.md`, `rules/effort/codex.md` and `rules/effort/agy.md`; read the file of the tool you dispatch to.

## Tiers (customizable)

This file names roles, not models: `big` (plans, reviews, advisor), `middle` (writes briefs, very easy changes), `small` (executes briefs, searches, runs commands). Which model fills each tier is set per tool in `rules/effort/<tool>.md` § Tier mapping. Change that table, not this file, to use other models or vendors; a personal override (one tier, one kind of work) goes in your own workspace rules.

## Model split: plan big, brief middle, execute small (mandatory)

Every delegated task runs this pipeline. No exceptions, no asking each time.

| Step | Who | Does |
|---|---|---|
| 1. Plan | big tier (main session) | always plans first: goal, approach, architecture, files in scope, acceptance checks |
| 2. Brief | middle tier | turns the plan into a step-by-step execution brief: exact files, edits, commands, checks, "stop and report one blocker" |
| 3. Execute | small tier | carries out the brief, code included; reports the diff and check output |
| Very easy task | middle tier | skips the brief and does it itself (one small, obvious change) |
| Search, lookup, research, summaries, and every command run: build, test, lint, install, git/ops, release, deploy, migrations, health checks | small tier | always; reports pass/fail + output excerpt; in parallel when independent, ≤9 items per batch; publish/irreversible steps still need the CEO's approval first |
| Review | big tier | reviews every diff and every piece of verification evidence before anything is reported |

- **Brief writer:** a brief names every reference by path (and its writer has read it), states what the user will see, restates every required format in full (never "as before"), states removals as greppable outcomes ("no `X` in these files"), checks real data for shapes and values before writing tests, and pins any baseline to the base commit, never a live checkout; browser checks run on copied data with cloud sync off, never on the user's live origin.
- **Announce before every piece of work.** Before any step starts, tell the user which model does what (model, effort, number of runs). Nothing runs before that line is shown.
- Requirement-path design still uses 2 subagents in parallel (Dev view + QA view, `rules/ai-sdlc-workflow.md`); their merged
  plan is step 1, then steps 2-3 apply.
- Multi-file executions: default to one executor; fan out to separate worktrees only when the task clears the threshold below.

## Parallel worktree teams (1 worktree per agent)

- **Small-task guard:** skip parallel worktrees for 1–2 file tasks or tightly coupled sequential edits (worktree setup, cold reads, and merge reconciliation cost more tokens than one executor). Fan out only for **`>= 3` disjoint files** across non-overlapping ownership sets, or clearly independent streams (e.g., Feature Dev + a slow E2E/regression QA suite).
- **Disjoint ownership & single-writer files:** freeze and commit shared interfaces/seams/schemas on the base branch before branching. Record an explicit `Allowed files` manifest per worktree in each brief and `<resolved-plans>/<slug>/handoff.md`. Leave shared barrels/manifests/registries (`Package.swift`, `Cargo.toml`, `index.ts`, `mod.rs`, `CHANGELOG.md`) owned by the main session post-merge, never edited in parallel.
- **Worktree visibility & 3-step sync:** linked worktrees share `.git` objects and `refs/heads/*`, not uncommitted edits or staging index.
  1. Worktree 1 makes a checkpoint commit (`feat/<slug>`) and records `<branch>@<short-sha>` in `<resolved-plans>/<slug>/handoff.md`.
  2. Worktree 2 verifies a clean working tree (`git status --porcelain`), runs `git fetch` if remote-backed, and syncs via `git rebase feat/<slug>` (or `merge --ff-only` / `checkout --detach` for read-only test runners).
  3. Worktree 2 logs the tested `git rev-parse --short HEAD` in `<resolved-plans>/<slug>/bug-report.md`.
  4. After the branch merges, remove its worktree and merged branch (dry run first; never a dirty or unmerged one), then re-run the installer/sync so delegated agents (e.g. agy's copy) get the merged rules.
- **Overlap check before any hand-off (planned team or ad hoc):** list files touched by other open worktrees (`git worktree list`, then per worktree `git -C <wt> diff --name-only origin/main...` plus `git -C <wt> status --porcelain`). If they overlap the new task's files, run the task after that branch merges, not in parallel.
- **Plan path & sequential integration:** pass the primary repo's resolved `<resolved-plans>/<slug>/` path in subagent briefs (both `hooks/_aodd_paths.py` and `aodd-hooks paths` resolve linked worktrees back to the primary repo name). Before merging, run an overlap/dry-run merge check, merge branches sequentially, and run a full post-merge build + test check on the integrated tree.
- **Post-scenario cheap QA/bug-find loop (token-saving default):** after Phase 3 scenarios exist (targeting existing suites/regressions, excluding unimplemented RED stubs), announce the run (§ Model split) and assign one `small`-tier worker starting at `low` effort (§ Effort ladder) in its own worktree to run tests, find bugs, and write a concise `bug-report.md` (failing ID, repro, `file:line`, error excerpt — delete/archive on closeout) for Phase 4 Dev to fix (QA never patches product code to pass a test). Fan out multiple `small`-tier runners only across **disjoint test suites, each in its own worktree** (never duplicate models on the same suite), and cap at 1 report-fix cycle before escalating to Dev/main.
- Tier names per tool: `rules/effort/<tool>.md` § Tier mapping; same pipeline everywhere.
- If the CEO explicitly names Luna as the implementer, honor that assignment for the
  requested implementation work (code, tests, rules, docs, configuration or other artifacts).
  The task still passes AODD triage, gets a bounded brief and acceptance checks, and the main
  session reviews the diff and verification evidence. This assignment does not authorize
  unrelated work or publish/irreversible actions.

## Cheap-model delegation

Search with the small tier, check with the middle tier, escalate to the `advisor` (big tier).

| Work | 1. Do it | 2. Check it |
|---|---|---|
| Search, lookup, research, file/log sweeps | small tier returns facts + paths, no dumps | middle tier reads the cited files itself before building on it |
| Code lookup (`project_search` or rg) | small tier returns file paths + edges | middle tier reads in full every file it will edit or judge |
| Run an approved build / test / deploy, verify a page | small tier reports pass/fail + output excerpt | middle tier re-checks the excerpt against the brief |
| Write or change code | small tier, from the middle tier's brief (middle itself when very easy) | main reviews every diff |
| Debug, plan, review a diff | main session | main |

A small-tier result is input, not a conclusion. The advisor (big tier only, never middle/small) gets a curated brief: decision,
options, constraints, evidence; it sees none of the conversation. At most two advisor calls per task, then tell the user.

- Do it yourself when the job is one short command, one lookup, or a file main must read anyway: a helper re-reads cold.
- Data over ~300 lines or 40KB (ingest, scrape, dump) goes to a small-tier subagent or a local script that prints a short summary.
- The subagent sees none of this conversation: pass the facts it needs. `aodd-hooks delegation-nudge` reminds after 8 lookups in a row.
- A background CLI agent gets `</dev/null` (`docs/codex.md`); check within a few minutes that it works.

## Effort ladder

Five levels, shared by every vendor: `low` < `medium` < `high` < `xhigh` < `max`.

- **Announce, then run.** Before each run, the user is told the model, the effort and the number of runs (see Model split). Wait for a yes on the first run of a plan; later runs in the same plan are announced but need no new yes. Ask again to add runs or raise effort outside the plan.
- **Start at `low`**, unless the ticket's `Effort:` line says otherwise.
- **Escalate one step at a time:** 3 consecutive unsuccessful attempts to solve the same diagnosed problem raise one step,
  `low` → `medium` → `high`. Count only attempts where the agent could change the outcome through its reasoning or implementation.
  Expected RED tests, unavailable dependencies/services, environment failures and missing permissions do not count; resolve or
  report those blockers instead. Still failing at `high`: stop and tell the user. No vendor switching.
- `xhigh` and `max` run only when a ticket says so or the ai-sdlc review stage requires `xhigh`.
- A passing check returns the task to its starting level.

## Model escalation (proposal, not active)

Status: proposal. It stays inactive until the CEO confirms the thresholds and the per-ticket budget below, and a bake-off
(see Bake-off) supports it. Until then the Model split table and the effort ladder above apply unchanged.

The model does not judge its own difficulty. Escalation runs on external signals only: check results, diff scope, review
verdicts and token use. Each ticket starts at its Model split tier and effort `low`.

Tier order: small → middle → big (advisor only). Escalate one tier when, on the same diagnosed problem:

1. A required check still fails after 3 consecutive attempts at `high` effort on the current tier.
2. The diff touches a file outside the brief's scope, or the main review rejects the diff twice.
3. The ticket's token budget is more than 50% spent with no passing check.

Rules for escalation:

- Expected RED tests, unavailable services, environment failures and missing permissions never trigger escalation (same as the effort ladder).
- The middle tier fixes from the failing check output; it does not re-plan. Re-planning stays with the big tier.
- The big tier is reached through the advisor, at most two calls per task (Cheap-model delegation). If it still fails, stop and report to the user.
- Each ticket records its tier path, effort per attempt, attempt count, pass or fail and total tokens, so the bake-off can measure the rule.
- Ticket token budget: `[CEO to set]`. A ticket that reaches its budget stops and reports, whatever its tier.

## Bake-off: a tier change is measured, not guessed

Before a model or default effort changes for a work type: pick 3-5 past tickets with known outcomes from `$AODD_PLANS`, run each
candidate on them, record pass rate, rework rounds, tokens and cost. Choose the higher pass rate when costs are within 20%
(a proposal, needs CEO confirmation); on equal pass rates choose the cheaper. Until a bake-off exists, keep the table default.

The small tier executing code is the default (Model split). Its brief always names the files it may touch, the acceptance checks and
"stop and report one blocker"; main reviews every diff. A project's own workflow may refine this split.
