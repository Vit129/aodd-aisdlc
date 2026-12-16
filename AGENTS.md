# Working on aodd-aisdlc

This repo is an installable package for Claude Code, OpenAI Codex, and Antigravity: AODD (an operating contract where a human decides, cheap models do mechanics, and an independent cross-family auditor checks the work on demand) plus ai-sdlc (a Dev/QA feature workflow with two approval gates). `./install.sh` copies it into an agent home; the files here are what gets installed. See `README.md`.

## Layout

- `rules/` the ai-sdlc workflow `ai-sdlc-workflow.md`, the one always-loaded rule file (inlined into Codex `AGENTS.md`, imported by Claude `CLAUDE.md`); `ai-sdlc/` (delegation, git-ops) and `effort/` (per-vendor syntax) are read by path on demand, so Codex and agy get them copied
- `skills/` chief-of-staff, ai-sdlc (+ `references/`), agent-ops, reverse-engineer-anything (REA; install.sh also runs `rea setup` per client, core not a module)
- `agents/` auditor and advisor subagent definitions
- `hooks/` the core hooks are subcommands of the Rust `aodd-hooks` binary (`hooks-rs/`; they advise, and only the hard-safety set in the README denies): done-gate, auditor-readonly, secret-read-guard, coding-rules-gate, dirty-branch-switch-guard, code-search-guard, work-log, delegation-nudge, subagent-rules (Claude only), `agy` (Antigravity adapter), `memory` (module). The Python file left here is `_aodd_paths.py` (path resolver, used by scripts and modules as the fallback when the binary is absent), plus the `test_*.py` files; `test_rust_parity.py` checks the binary against it
- `scripts/` `audit.py` (cross-family audit), `fetch-hooks-binary.sh` (prebuilt `aodd-hooks` download when cargo is absent), `skill_learning_report.py` (curator), `skill_trigger_eval.py` (does a model open a model-invoked skill on its own), `agent_ops_gather.py`, REA version and registration check is `aodd-hooks rea-check` (`--update` to fix), agy-proposal evidence check is `aodd-hooks check-agy-proposal`, install test
- `optional/<module>/{skills,rules,hooks,scripts,schedules}/` modules the installer adds only when chosen: `memory` (its hooks are `aodd-hooks memory` subcommands) and `schedules` (`aodd_job.py` runner, `install-schedules.py`, `schedules/jobs.json` + prompt templates). Everything under a module is installed flat into the same top-level folder as core (`optional/schedules/scripts/x.py` -> `<home>/scripts/x.py`); a module hook finds `_aodd_paths.py` next to itself when installed and in the repo's `hooks/` when run from here. `optional/mods/safety-guard/` is a standalone Claude plugin mod (installed directly, not via `install.sh --with`).
- `docs/` skill-learning procedure, audit procedure, Codex and Antigravity notes
- `scripts/git-hooks/` `pre-commit` (neutrality scan) and an optional `post-merge` (re-install after main changes, then `AODD_POST_INSTALL`; active only when `core.hooksPath` points here AND `AODD_AUTO_INSTALL=1`)
- `install.sh` installer (`--dry-run`, `--check` drift report, `--detect`, `--claude-md`, `--codex`, `--agy`, `--with <modules>`, `--all`, `--core-only`, `--yes`; `--project <repo>` deploys the same files into that repo's `.claude/` instead, see README)

## Check your change

```bash
cargo build --manifest-path hooks-rs/Cargo.toml && cargo test --manifest-path hooks-rs/Cargo.toml
for t in hooks/test_*.py scripts/test_*.py optional/*/scripts/test_*.py; do python3 "$t"; done    # each prints "ok"
python3 -m py_compile hooks/*.py scripts/*.py optional/*/scripts/*.py && bash -n install.sh install-agy.sh
T=$(mktemp -d); CLAUDE_HOME=$T/c AODD_HOME=$T/a CODEX_HOME=$T/x ./install.sh --dry-run --all --codex   # install preview, writes nothing
```
Or run `make check` to execute the full suite.

`scripts/test_install.py` also does real installs into temp homes (core, modules, idempotency); it sets `AODD_SCHEDULES_DRY_RUN=1` so no crontab or LaunchAgent is ever written. Never run a real `install-schedules.py` in tests: point `AODD_CRONTAB` at a fake binary and `AODD_LAUNCHAGENTS_DIR` at a temp dir, as `optional/schedules/scripts/test_install_schedules.py` does.

## Conventions

- Python is standard library only (3.10+). No new dependency.
- A module never changes core behaviour: its hooks are registered only when chosen, and a core file never imports from `optional/`.
- Hooks fail open: any error means allow, and installed hook commands exit 0 if the file is gone.
- Hooks advise; only the hard-safety set in README denies. A PreToolUse hook emits `additionalContext`, a Stop hook `systemMessage`, each once per session (silent without a `session_id`); never `exit 2` or `decision: block`.
- Every hook and script has a `test_*.py` next to it. Tests use stub models, never network or real CLIs.
- State lives only under `AODD_HOME` (default `~/.aodd`), moved piecemeal by `AODD_REPORTS`, `AODD_STATE`, `AODD_PLANS` (may contain `{project}`), `AODD_WORKLOG`, `AODD_MEMORY` (an os.pathsep list is allowed); also `AODD_RECALL_EXTRA` (extra globs memory-recall searches under each memory root), `AODD_DIGEST` (session digest path template with `{project}`), `AODD_PROJECT_ALIASES` (`name=alias,...`), `AODD_REPORT_KINDS` (report kinds announced at session start), `AODD_AGY_TRANSCRIPTS` (Antigravity transcript dirs for the agent-ops gather), `AODD_WORKLOG_SKIP` (path globs the Work Log skips), `AODD_WORKSPACE` (where the session-start queue shows, default the Claude home), `AODD_REPOS` (folders of git repos for the pending-work job and project skills). Others set by tests/tools only: `AODD_SCHEDULES_DRY_RUN`, `AODD_LAUNCHAGENTS_DIR`, `AODD_CRONTAB`, `AODD_CODING_RULES`, `AODD_REA_CMD`. Read paths only through `hooks/_aodd_paths.py` (install.sh copies it next to the hooks); tests point `AODD_HOME` at a temp dir and clear the others.
- install.sh never deletes; a differing file is kept as `<file>.aodd-bak` (`--no-backup` / `AODD_NO_BACKUP=1` turns every backup off).
- Keep the package neutral: no personal names, machine paths, project names or dated provenance. Check with
  `grep -rniE '/Users/|/home/|@[a-z0-9-]+\.(com|dev)' . -I --exclude-dir=.git` plus the names you know to avoid.
- A rule change that drops or renames a term, tool, gate or path adds the old wording to `RETIRED` in `scripts/test_retired_terms.py` in the same PR; `make check` then lists every file still using it. A rule with one home file gets a signature in `SINGLE_HOME` (`scripts/test_single_source.py`); other files point to the home instead of restating it.
- Do not push or commit to `main` without the owner's say-so.

## Public API (adapters depend on it)

Other tools wrap these hooks by loading them by path, so these names are a contract. `hooks/test_public_api.py` fails if one disappears; renaming or removing one is a breaking change (major version).

- `aodd-hooks <subcommand>` (`hooks-rs/src/main.rs`): `paths`, `dispatch`, `auditor-readonly`, `subagent-rules`, `delegation-nudge`, `dirty-branch-switch-guard`, `coding-rules-gate`, `code-search-guard`, `done-gate`, `secret-read-guard`, `work-log`, `check-agy-proposal`, `rea-check`, `secret-scan`, `memory` (including `memory resolve`, which callers outside this package use to find a path's project memory; it takes `--vault`, `--personal`, `--company` instead of the env vars); `memory notes <context|read|write|list|find|neighbors|wiki-read|wiki-write|wiki-query|wiki-lint|wiki-queue|search|timeline|get_observations|project_search> [--vault DIR] [JSON args]` and `memory mcp [--vault DIR] [--fallback CMD]`, the shared-notes tools and the `memory` MCP server that serves them (`--fallback` forwards other tools to another stdio MCP server; `AODD_VECTOR_CMD` names an optional JSON-lines semantic worker; the wiki tools take optional `AODD_WIKI_SOURCES_CMD`, `AODD_CODE_CHECK_CMD` and `AODD_WIKI_AFTER_WRITE` commands, reported "unavailable" when unset; the session tools read `AODD_SESSION_DB` (refreshed by `AODD_SESSION_INDEX_CMD`) and `AODD_HISTORY_DB`; `project_search` takes `AODD_CODE_GRAPH_BIN`). Renaming one is breaking; the Rust functions behind them are internal.
- `hooks/_aodd_paths.py`: `home()`, `reports()`, `state()`, `plans(cwd)`, `project(cwd)`, `worklog()`, `memory()`, `memory_dirs()`, `claude_home()`, `workspace_dirs()`, `session_id(transcript)`
- Extension point: `$AODD_HOME/extensions/agent-ops.md`, read by the agent-ops skill when present. The only one.

## Versioning and releases
- `VERSION` holds the current semver; `CHANGELOG.md` is generated by git-cliff (`cliff.toml`); commit types are in `rules/coding.md` § Commit Style; the release steps are in `skills/delivery-workflow/SKILL.md`.
- Release: run `python3 scripts/release.py [patch|minor|major]` from a clean, synchronized `main` after the release gates pass; `--resume` and `--dry-run` are in the README.
- Pre-commit neutrality scan: `git config core.hooksPath scripts/git-hooks` once per clone; put your own names/paths to block in `.git/aodd-private-names` (one regex per line, never committed).
