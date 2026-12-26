# aodd-aisdlc

> Scope: the files in this repo (README, PRODUCT, PROJECT_STRUCTURE, ARCHITECTURE, CLAUDE.md, Makefile, .gitignore, git hooks) describe the aodd-aisdlc package itself. A workspace that installs the package may keep its own files with the same names for its own setup; those are separate files, not copies, and neither replaces the other.
>
> - Product: `PRODUCT.md`
> - Structure: `PROJECT_STRUCTURE.md`
> - Architecture: `ARCHITECTURE.md`
> - Working guide: `AGENTS.md`

Two things for Claude Code that work together:

- **AODD** (AI Orchestrator Driven Development): an operating contract. You are the CEO. The main agent is your chief of staff / orchestrator. Cheap models take the routine work. An independent auditor you choose (a different model family is recommended) checks on request, or when the agent proposes it for risky work.
- **ai-sdlc**: a Dev/QA feature workflow. Interview, architect, QA design (tests RED), dev (GREEN), QA verify, with two approval gates (mock approval; scenario list + test seams). Smaller features ask for both in one go. From there it works alone until you get a draft PR and a localhost link to try.

## The flow

```
you (CEO) ── request ──> choose path by what changes
                         │
                         ├── question ──> answer
                         └── file change ──> Light / Logic / Design / Requirement
                                               │
                                   Dev + QA for the chosen path
                                   Requirement: Gates 1–2
                                               │
                                   verification evidence
                                   optional approved audit
                                               │
                                   report ──> requested delivery
```

Every change runs `ai-sdlc` (`rules/ai-sdlc-workflow.md`); phases are skipped when not needed, and only the requirement path has the two gates. Large work goes through `chief-of-staff`. The audit is on demand only. Anything that spends money, reaches an outside party or is irreversible always stops for you.

A required plan lives in Markdown and evolves with approvals. For Requirement work, Gate 1 approves
the openable mock before implementation design files are written. Plan labels progress from Draft to
Design approved, Scenarios approved, and Ready for coding. A complete brief can skip the questions. See [interview and plan readiness](skills/ai-sdlc/phases/phase1-interview.md).
Requirement work always includes scenarios. Manual checks are supported with a reason and recorded steps/results;
they retain scenario and verification-boundary approval. See [QA design](skills/ai-sdlc/phases/phase3-test-plan.md).
For a single step, use `/ai-sdlc <phase> <slug>` ([phase entries](skills/ai-sdlc/references/phase-skills.md)).

Passing scenarios that cover the delivered changes can be reused for an authorized push, release or deploy;
there is no additional Test-Before-Deliver pass. Changed inputs require the affected checks again, while required
project gates and artifact identity still apply. The policy is in
[verification evidence](rules/ai-sdlc-workflow.md#verification-evidence).
Documentation and implementation can be separate commits for the same task.
Coding always routes into `delivery-workflow`. A change without coding follows that delivery process with `skip`,
keeping the version unchanged unless you explicitly request a bump. This routing does not expand merge or deploy permission.
Agent effort increases for repeated unsuccessful problem-solving attempts, excluding expected RED or external blockers;
see the [effort ladder](rules/ai-sdlc/delegation.md#effort-ladder).

## What is in the box

| Path | What |
|---|---|
| `rules/ai-sdlc-workflow.md`, `rules/ai-sdlc/`, `rules/effort/` | the always-loaded contract and workflow (triage, boss mode, paths), with delegation and git rules in `rules/ai-sdlc/` read on demand, and per-vendor effort syntax |
| `rules/ai-sdlc-workflow.md` | the 5-phase workflow spine and approval gates; per-phase detail in `skills/ai-sdlc/phases/`, loaded only when you reach that phase |
| `skills/chief-of-staff`, `skills/ai-sdlc` (+ `references/`), `skills/agent-ops` | orchestrator, workflow, monthly team review |
| `agents/auditor.md`, `agents/advisor.md` | independent auditor, second-opinion expert |
| `aodd-hooks done-gate` | Stop hook: one note to the user (`systemMessage`, never a block) when a progress file still has open checkboxes, a scenario is marked PASS without a test file or a recorded passing run, the audit is not PASS, or code files were edited with no progress file touched |
| `aodd-hooks auditor-readonly` | PreToolUse hook: an auditor run (`AODD_AUDITOR=1`) cannot write; the sandbox of the independent auditor, never fires in a normal session |
| `aodd-hooks secret-read-guard` | PreToolUse hook: printing a secret file (`.env`, keys, configs with a real token shape) is denied and `--show <file>` gives a masked view; edits and key-name-only matches get one line of advice |
| `aodd-hooks coding-rules-gate` | PreToolUse/PostToolUse hook: the first code edit of a session gets one reminder to read `rules/coding.md` (if you have one) and the project's `ARCHITECTURE.md`; the edit always goes through |
| `aodd-hooks delegation-nudge` | PostToolUse hook: one reminder per session to hand lookups and big outputs to a small-tier subagent, named from `rules/effort/models.json` (`AODD_DELEGATION_NUDGE=0` turns it off). PreToolUse (Agent/Task, main session only): denies a subagent prompt that carries git/release ops (`git push`, `gh release`, ...) unless it runs on the small-tier model or holds `[model-override: user]` |
| `aodd-hooks compact-guard` | PostToolUse hook: one advisory reminder per compaction cycle when the latest transcript turn crosses `AODD_COMPACT_WARN_TOKENS` (default `400000`; `0` disables), pointing to `rules/compact.md` before suggesting `/compact`. Resets when context drops below half the threshold |
| `aodd-hooks memory project-memory start\|stop [--runtime claude\|codex\|antigravity]` | SessionStart (`dispatch SessionStart`): injects the project's central vault INDEX; `stop` (Codex/agy adapters, not registered for Claude): one request per session to record distilled knowledge when the repo changed. Only Personal projects and tool workspaces; same vault gating as `unified-memory-guard`; `CLAUDE_PROJECT_MEMORY=0` disables `stop` |
| `aodd-hooks dirty-branch-switch-guard` | PreToolUse hook: one reminder per session before a branch switch or new worktree while earlier work is uncommitted; the command still runs |
| `aodd-hooks code-search-guard` | tool-neutral code-search guard (replaces an older, tool-named hook; the installer drops the old registration): one `project_search` reminder per session before the first raw search, and, only with `AODD_INDEX_ON_STOP=1`, an index refresh at Stop when code changed; a silent no-op unless a search backend is configured (`AODD_INDEX_CMD`) |
| `aodd-hooks work-log` | Stop hook: one record per session (tokens, tool calls, rework signals); `--report YYYY-MM` |
| `scripts/skill_learning_report.py`, `scripts/agent_ops_gather.py` | the curator (stale/archive/merge candidates, capture yield) and the agent-ops input gatherer |
| `scripts/skill_trigger_eval.py` | measures whether a model opens a model-invoked skill on its own, from unseen user phrasings; under half → make it user-invoked |
| `optional/` | the modules below, each in `optional/<module>/{skills,rules,hooks,scripts,schedules}/` |
| `scripts/audit.py` | runs the independent audit with the user-chosen auditor and writes the report |
| `aodd-hooks check-agy-proposal` | rejects another agent's skill proposal that lacks evidence (retired the earlier Python script) |
| `docs/skill-learning.md` | how skills improve themselves |
| `install.sh` | installs into Claude Code (and Codex with `--codex`, Antigravity CLI with `--agy`; see `docs/antigravity.md`) |
| `AGENTS.md`, `CLAUDE.md` | guide for working on this repo itself (`CLAUDE.md` is one line: `@AGENTS.md`) |

## Requirements

- Claude Code
- Python 3.10+ (standard library only)
- git
- `gh` CLI for the PR steps of the git ops rules (any other git host works if you adapt that step)
- Optional: the OpenAI Codex CLI (`codex`) as a Codex target and as an auditor option.
- The hook binary `aodd-hooks` is built with `cargo` when it is present. Without `cargo` the installers download the prebuilt binary from the GitHub Release of this VERSION, checked by SHA-256 (`scripts/fetch-hooks-binary.sh`); it exists for Apple Silicon Macs only, so Intel Macs and Linux need `cargo`. When neither works, the install still completes and no hooks are registered.

## Install

```bash
git clone https://github.com/<owner>/aodd-aisdlc.git && cd aodd-aisdlc
./install.sh                    # copy files, register hooks, import the workflow in CLAUDE.md
```

`./install.sh --detect` lists the coding agents on this machine (Claude Code, Codex, Antigravity, Cursor, Copilot, OpenCode, Hermes, Kiro, Aider, Goose, Grok, Pi, OpenClaw; found by binary on PATH or home dir). A terminal install offers Codex and Antigravity when found; the others are listed as having no installer yet. It also notes when neither `agy` nor `codex` is present, since `scripts/audit.py` then has only Claude auditors available.

Update: `git pull && ./install.sh` (re-running is safe; changed files are kept as `.aodd-bak`). A non-terminal re-run (the post-merge hook) also updates a Codex or Antigravity home that already has an aodd install, but never adds a new one. `./install.sh --check` copies nothing: it prints `DRIFT <file>` for every installed file that differs from this checkout and exits 1 on any. To make it automatic after every pull, enable the post-merge hook (below).

In a terminal the installer asks about each optional module (one line each, default no) and, for `schedules`, which times to use. To skip the questions:

| Flag | Effect |
|---|---|
| `--with memory,schedules` | install these modules (core is always installed) |
| `--all` / `--core-only` | every module / none |
| `--yes` | ask nothing: core only unless `--with`/`--all` is given; schedules use their default times |
| `--dry-run` | print everything, write nothing (also previews the schedule entries) |
| `--codex`, `--agy` | also install into the selected agent homes |

Modules are additive: add one later with `./install.sh --with <module>`; modules you do not name are left as they are.

### Per repository (`--project`)

`./install.sh --project <repo> [--project <repo> ...]` deploys the whole system into each repository instead of the Claude home, so the repo carries its own copy:

- the same skills, agents, rules, hooks, scripts and docs go into `<repo>/.claude/` (Claude Code loads `.claude/rules/` and project skills itself);
- hooks are registered in `<repo>/.claude/settings.json` with paths relative to `$CLAUDE_PROJECT_DIR`, so the committed file has no machine path, and each hook gets `CLAUDE_HOME` pointed at the repo's own `.claude/`;
- an active global hook registration replaces the matching project registration (same event, script and arguments); existing project duplicates are removed, while unrelated project hooks remain. Without a matching global hook, the project keeps its own;
- `AGENTS.md` gets a short block between `aodd:begin`/`aodd:end` markers (created if missing; hand-written content is kept) that points at `.claude/rules/ai-sdlc-workflow.md`, so the contract is not loaded twice (Claude Code auto-loads that rule file; the Codex home install still inlines it). Codex and Antigravity read the pointer; `CLAUDE.md` gets an `@AGENTS.md` line (created, or appended if missing; the rest of the file is kept). An older inlined block is replaced in place. With a global workflow installed, the duplicate project workflow and managed block are retired instead;
- `.gitignore` gets `__pycache__/`; no backups for routine copies (git is the backup); explicitly retired legacy rules are preserved as `.aodd-bak` files, so review with `git -C <repo> status && git -C <repo> diff`. Nothing is committed.

Full by default: every module that works per repository (memory). `--core-only` skips modules. Skipped with a printed reason: `schedules` (crontab / LaunchAgents are per machine), `rea setup` (per machine), Codex and Antigravity (their homes are global). Paths matching `AODD_COMPANY_PATHS` (colon-separated globs, set in your shell, e.g. `AODD_COMPANY_PATHS="$HOME/work/*"`; the package ships none) are refused unless `AODD_ALLOW_COMPANY=1`, and a path that is not a git repository is refused. `--dry-run` shows the plan and writes nothing.

- Target is `~/.claude`; set `CLAUDE_HOME` for another location.
- Existing files that differ are printed as `UPDATE` and the old content is kept as `<file>.aodd-bak`. Nothing is deleted. `--no-backup` (or `AODD_NO_BACKUP=1`, e.g. when another tool already mirrors these files) makes no `.aodd-bak` files at all.
- Hooks are added to `settings.json` additively and idempotently (a `settings.json.aodd-bak` is made once). Each command is fail-open: `f=...; [ -x "$f" ] || exit 0; exec "$f" ...`, so removing a hook file never breaks Claude Code.
- All state lives under `AODD_HOME` (default `~/.aodd`), each part movable with an optional env var (set them in `settings.json` `env` or your shell). `hooks/_aodd_paths.py` is the one resolver all hooks and scripts use (installed with them):

  | Variable | Default | Holds |
  |---|---|---|
  | `AODD_HOME` | `~/.aodd` | root of the three below |
  | `AODD_REPORTS` | `$AODD_HOME/pending-reports` | audit and agent-ops reports, agy proposals; decided ones in `done/` |
  | `AODD_STATE` | `$AODD_HOME/state` | hook state |
  | `AODD_PLANS` | `$AODD_HOME/plans` | `<feature>/` briefs, `ai-sdlc-task-progress.md`, handoffs. May contain `{project}`, the git repo folder name of the session's working directory, e.g. `/notes/{project}/plans` |
  | `AODD_WORKLOG` | `$AODD_HOME/work-log` | Work Log, one `<YYYY-MM>-<DD>-<DD>.jsonl` per week (days 1-7, 8-14, 15-21, 22-28, 29-end; older months may hold one `<YYYY-MM>.jsonl`); if you set it and its parent folder is missing, entries go to `$AODD_STATE/work-log/` with a `note` field |
  | `AODD_WORKLOG_SKIP` | empty | path globs (`:`-separated) of session folders the Work Log must not record |
  | `AODD_MEMORY` | `$AODD_HOME/memory` | memory module: `knowledge/*.md`, `<project>/SESSION-TOPICS.md`; may be a `:`-separated list of roots (the first is where notes are written, all are searched) |
  | `AODD_WORKSPACE` | the Claude home | memory module: folders (`:`-separated) where the report queue is shown at session start |
  | `AODD_VAULT_REPO` | empty | memory vault: the checkout of your shared memory repo (a folder with `memory-vault/` inside). Vault hooks are inert unless this is set and the folder exists. The installer asks for it when you choose the memory module |
  | `AODD_PERSONAL_ROOT` | empty | memory vault: the folder that holds your Personal projects. Without it only tool workspaces map to the vault; the per-project mapping is off |
  | `AODD_VAULT_REMOTE` | empty | memory vault: remote URL, used only in the "clone it" hint when the checkout is missing |
  | `AODD_COMPANY_ROOTS` | empty | memory vault: `:`-separated Company folders that are never read or written centrally |
  | `AODD_RECALL_EXTRA` | empty | memory-recall: `:`-separated globs under each memory root of extra files to search (e.g. `*/PLAYBOOK.md`); a repo's own `agent-memory/` is searched when present |
  | `AODD_DIGEST` | `$AODD_MEMORY/{project}/SESSION-TOPICS.md` | session-start: path template (with `{project}`) of the last-session digest |
  | `AODD_PROJECT_ALIASES` | empty | session-start: `name=alias,...`, a project folder `name` also reads the digest stored under `alias` |
  | `AODD_REPORT_KINDS` | `agent-ops,housekeeping,pending-work` | session-start: comma list of report kinds (`<kind>-*.md` in `$AODD_REPORTS`) announced once |
  | `AODD_AGY_TRANSCRIPTS` | `~/.gemini/antigravity/brain`, `~/.gemini/antigravity-cli/brain` | agent-ops gather: `:`-separated Antigravity transcript dirs for its usage section; nothing found, no section |
  | `AODD_REPOS` | empty | schedules and the curator: folders holding your git repos (pending-work report, project-scoped skills) |

  The installer writes the `AODD_*` path variables to `settings.json` `env` only for those you have set in your shell when you run it (an existing different value is kept and reported); unset ones stay at their defaults.

  `python3 hooks/_aodd_paths.py reports|state|plans [cwd]` prints the resolved path.
- **Your own agent-ops steps**: if `$AODD_HOME/extensions/agent-ops.md` exists, the agent-ops skill also follows it. That is the only extension hook; there is no plugin framework.
- **Optional post-merge hook** (off unless you enable it): `git config core.hooksPath scripts/git-hooks` plus `AODD_AUTO_INSTALL=1` in your environment makes `scripts/git-hooks/post-merge` run `./install.sh` after a merge or pull that changes this repo's main branch, then, only if `AODD_POST_INSTALL` is set, that command (for example a script that mirrors the installed files to other tools). One runner at a time (a `mkdir` lock, 30 s debounce), output in `$AODD_STATE/post-merge.log`, never blocks git. It runs `install.sh` as the current checkout, so it only installs what you merged.
- The installer imports `rules/ai-sdlc-workflow.md` in `CLAUDE.md` automatically.
- **Upgrading from a release that had rules/aodd.md**: the installer retires `<home>/rules/aodd.md` to a non-loading `.aodd-bak` backup. Review any older `<home>/rules/aodd/` directory separately. An old `@rules/aodd.md` line in `CLAUDE.md` is replaced by `@rules/ai-sdlc-workflow.md`. The installer also writes `claudeMdExcludes` to `settings.json` so Claude Code loads only `rules/ai-sdlc-workflow.md` at session start (your own entries are kept).

### Companion skills and plugins

- **Code search backend** (optional, no specific tool required): agents search code with `project_search` (one call returns text hits and, if a graph backend is behind it, graph hits). Code structure goes to the graph first; `rg` + `Read` handle exact text and always work as the fallback when no backend is configured or its index is stale. To plug in an index, set `AODD_INDEX_CMD` to the command that builds or refreshes it (`{root}` is replaced by the project root); if unset and an external user-workspace script at `<claude home>/scripts/lib/project_search.py` exists (not shipped by this package), the guard uses `python3 <that file> index <root>` as the index command when forced on. The guard does not reindex at Stop by default (a backend with its own file watcher stays fresh on its own); set `AODD_INDEX_ON_STOP=1` to run the index command once per turn when code changed. Set `AODD_SEARCH_CLI` (comma-separated command names) so calls to your backend CLI count as "searched". Index output is generated: never track it in git. `AODD_SEARCH_GUARD=auto|on|off` (also `0`/`1`) controls the guard; `auto` (default) stays silent unless `AODD_INDEX_CMD` or `AODD_CODE_GRAPH_BIN` is set and `CODE_SEARCH_BACKEND != none`.

## Optional modules

Core works alone. Each module is a folder `optional/<module>/` with its own `skills`, `rules`, `hooks`, `scripts`, `schedules`; its hooks are registered only when you choose it. `rea` is the exception: it ships no files, the installer only runs REA's own setup.

| Module | Gives you | Details |
|---|---|---|
| `memory` | agents recall past decisions and lessons across sessions and projects | these are `aodd-hooks memory recall` (UserPromptSubmit), `memory write-scan` (PreToolUse), `memory session-start` and `dispatch SessionStart` = `memory project-memory start` (SessionStart); `memory recall` adds up to 5 pointers + a one-line gist from `knowledge/*.md` under `$AODD_MEMORY` and from Claude's auto-memory notes; `memory write-scan` refuses to store a real credential in a memory file and only advises (once per session) on an injection phrase or invisible unicode; `memory session-start` shows the project's last session digest and, in the workspace only, new reports, agent proposals and audits that need you |
| `schedules` | weekly team review, cleanup report and backups run by themselves at times you pick | `scripts/install-schedules.py` writes cron lines (Linux) or launchd agents (macOS) with absolute paths resolved at install time; jobs run `scripts/aodd_job.py` |
| `rea` | [REA](https://github.com/morluto/rea) skill and MCP setup for shipped binaries, Electron/JS apps, Android, firmware | runs `rea setup --client <claude_code, codex, antigravity> --yes` (`rea` on PATH, else `npx -y rea-agents@6.8.0`, needs Node; `--dry-run` passes `--dry-run`). Later, `aodd-hooks rea-check` reports installed vs latest and `rea doctor` per agent; `--update` upgrades `rea-agents`. REA owns its skill: this package never copies, updates or removes it |

Add one later: `./install.sh --with memory` (or `--with memory,schedules,rea`). For the standalone safety-guard plugin mod, see `optional/mods/safety-guard/`.

Shared vault/notes and search tools ship in `aodd-hooks` (`memory resolve`, `memory notes`, `memory mcp`, `secret-scan` — covering notes, FTS5 ranked find, wiki, session search over `AODD_SESSION_DB`, and `project_search`); pass `--profile` (`AODD_MCP_PROFILE`, default `full`; `core` lists 5 tools, `lean` 8) or `--tools` (`AODD_MCP_TOOLS`) to trim `tools/list` while `tools/call` still serves all tools. Optional external transcript indexers and semantic workers plug in via `AODD_SESSION_INDEX_CMD` and `AODD_VECTOR_CMD`.

### Schedules

| Job | Default time | Produces |
|---|---|---|
| `agent-ops` | Monday 09:00 | `agent-ops-<date>.md` in `$AODD_REPORTS`: at most 5 proposed team changes, each with its evidence (a small-tier model writes it from the gathered Work Log, skill usage and curator output) |
| `housekeeping` | Monday 09:15 | `housekeeping-<date>.md`: old transcripts, stale hook state and `.aodd-bak` files that could be cleared; it deletes nothing |
| `pending-work` | daily 08:45 | `pending-work-<date>.md`: uncommitted work, unpushed commits and unmerged branches in the repos under `$AODD_REPOS`; written only when something is pending, no model |
| `memory-backup` | daily 22:00 | a git commit (and a push when a remote is set) of `$AODD_MEMORY`; needs the `memory` module; skipped when the folder is not a git repo |

- Model jobs run `claude -p --model <read model> --effort <read effort> --tools ""` (both from `rules/effort/models.json`) with the prompt on stdin: the model sees only the gathered data and has no permission to write. The wrapper writes the report; a failed or empty model answer writes nothing and exits 1, so the log shows it and the next run retries.
- Logs: `$AODD_STATE/logs/<job>.log`. Reports show up once at the next session start in the workspace (memory module).
- Change times by re-running: `python3 <claude home>/scripts/install-schedules.py --set agent-ops="fri 17:30" --set housekeeping=off` (`HH:MM`, optionally `daily` or a weekday first). Entries are replaced in place, so it is safe to repeat. `--dry-run` prints what would be written; `--list` shows jobs and defaults.
- Run a job by hand through the same wrapper: `python3 <claude home>/scripts/aodd_job.py agent-ops`.

### Hooks advise; the hard-safety set denies

Hooks add one line of context (PreToolUse `additionalContext`, Stop `systemMessage`), once per session, and never block a command or a stop; with no `session_id` or on any error they stay silent. The only denies left:

| Hook | Denies exactly | Why |
|---|---|---|
| `aodd-hooks secret-read-guard` | printing a secret file or keychain secret into the session: the Read tool, a Grep path/glob or NotebookEdit that names one (a folder-wide Grep is not blocked), any Bash command (commit message text aside) naming `.env*`, `*.pem`/`*.key`/`*.p12`/`*.keystore`, `.netrc`/`.npmrc`/`.pypirc`, a non-code file named `*secret*`/`*credential*`, or a config file holding a real token shape (including inside interpreter one-liners, subshells, and redirects), or `security find-generic-password`/`find-internet-password` with `-w`/`-g`. Only metadata commands (`ls`, `stat`, `test`/`[`, `git check-ignore`/`status`/`ls-files`, `file`) and `--show` are allowed; edits, key-name-only matches and recursive grep only advise. Limit: a name built at runtime (e.g., `'.e'+'nv'`) cannot be caught by text matching | the value lands in the transcript and at the model provider; the key must then be rotated |
| `aodd-hooks memory unified-memory-guard` (in `dispatch PreToolUse`) | a Write/Edit to `<personal>/<proj>/agent-memory/` or a curated item of `~/.<tool>/agent-memory/` | it would recreate a second copy of memory that lives only in the central vault; denied with the vault path. Inert unless `AODD_VAULT_REPO` is set and that folder exists; the per-project part needs `AODD_PERSONAL_ROOT` (see the env table) |
| `aodd-hooks memory write-scan` (memory) | writing a real token shape into a memory `.md` | memory auto-loads into every later session and is pushed to a git remote |
| `aodd-hooks auditor-readonly` | writes, only in a process started with `AODD_AUDITOR=1` by `scripts/audit.py` | the auditor's read-only sandbox; a writing auditor voids its own audit |
| `aodd-hooks delegation-nudge` (PreToolUse Agent/Task, main session only) | a subagent prompt that carries git/release ops, unless it runs on the small-tier model or holds `[model-override: user]` | git and release ops run on the small ops runner (`rules/ai-sdlc/git-ops.md`) |

## How the audit works

On your yes, the work is checked by an independent auditor that never sees the worker's argument (you choose the auditor via `--auditor` or `AODD_AUDITOR_PICK`; any model is allowed, including the same one as the worker); the brief is built from your own messages and the diff, and a FAIL or DISPUTED verdict goes to you as is. Details, auditor options and the report format: [docs/audit.md](docs/audit.md).

## Skill capture (self-improving skills)

Closing a feature records lessons in `## Retro` and patches the governing skill; other agents raise evidence-gated proposals (`aodd-hooks check-agy-proposal`). Details: [docs/skill-learning.md](docs/skill-learning.md).

## Codex

`./install.sh --codex` also installs into `${CODEX_HOME:-~/.codex}` (skills, agents, inlined rules, hooks, Codex as auditor). What works and what was verified: [docs/codex.md](docs/codex.md).

## Release

Run `make start` interactively and choose check, patch, minor, or major. Non-interactive callers can run `make start patch`, `make start minor`, `make start major`, or `make check`. To commit explicitly staged files, pass `msg="feat: description"`; unstaged and untracked files must be resolved first. From a feature branch the workflow checks the branch, pushes it, creates or reuses a PR, squash-merges it without bypassing required checks, updates the clean main checkout and releases from the merged commit. Preview with `python3 scripts/release.py patch --dry-run`. The release updates version metadata and changelog, runs `make check`, then tags and publishes only if the gate passes. Use `--resume` to complete a pending release. Requires `git-cliff` and an authenticated `gh` CLI.

## Tests

The test command is in `AGENTS.md` under "Check your change".

Tests point `AODD_HOME` at a temp directory and use stub models; no network, no `agy`, no real Claude calls.

## Uninstall

Delete the files this repo copied (for Codex: from `$CODEX_HOME`, also the block between the `aodd:begin` and `aodd:end` markers in `AGENTS.md` and the hook entries in `hooks.json`) from your Claude home, remove the matching hook entries from `settings.json` (or restore `settings.json.aodd-bak`) and the `@rules/ai-sdlc-workflow.md` line from `CLAUDE.md`, and optionally delete `~/.aodd`. Because the hook commands are fail-open, deleting only the hook files already makes them inert.

- **Core**: `skills/{chief-of-staff,ai-sdlc,agent-ops}`, `agents/{auditor,advisor}.md`, `rules/ai-sdlc-workflow.md`, `rules/ai-sdlc/`, `rules/effort/`, `hooks/_aodd_paths.py` plus the `aodd-hooks` binary (`hooks/aodd-hooks`), which runs the core hooks as subcommands, `scripts/{audit,skill_learning_report,skill_trigger_eval,skill_ab_eval,agent_ops_gather}.py`, `docs/skill-learning.md`, plus the skills `sdlc-review`, `debug` and `incident` and the `env` keys you had it write.
- **rea**: run `rea uninstall`; it removes the skill and the MCP entry that `rea setup` added.
- **memory**: the `aodd-hooks memory recall|write-scan|session-start` entries and the three entries (`UserPromptSubmit`, `SessionStart`, and `memory-write-scan` under `PreToolUse`) in `settings.json`. Your `$AODD_MEMORY` notes are yours; the installer never touches them.
- **schedules**: first `python3 <claude home>/scripts/install-schedules.py --uninstall` (removes the `# aodd:begin` ... `# aodd:end` cron block or the `com.aodd.*` launch agents; `--dry-run` previews), then delete `scripts/{install-schedules,aodd_job}.py` and `schedules/`.

## Contributors

Developed and maintained by the **aodd-aisdlc contributors** and **Claude** (Anthropic).

## Credits

Many of the working rules here adapt ideas from pstack, made by [poteto](https://x.com/poteto) (Lauren Tan). Others come from Matt Pocock's skills (interview, test-first loop, two-axis review, ADR criteria) and thananon's 9arm-skills (debugging, incident records, loop breaking). Each borrowed rule, with its source file, sentence and license status, is in [docs/credits.md](docs/credits.md). The pstack ones include reader load, looking where grep stops, attacking the premise, speedup checks, the visual parity baseline, proof by run and the decision trail. Thank you!

## License

Apache License 2.0, see `LICENSE` and `NOTICE`. Releases up to v0.3.6 were published under MIT and remain
available under those terms (`LICENSE-MIT`).
