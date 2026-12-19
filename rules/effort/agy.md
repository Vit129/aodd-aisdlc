# agy effort mapping

Scope: only for Antigravity (`agy`). Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

## Where the model comes from

- **App selection:** the model comes from what the user selected in `~/.gemini/antigravity-cli/settings.json` (`AGY_SETTINGS_PATH` overrides the path). Do not hardcode model family names or ids.
- **Planner/executor rule:** when `model` starts with `Orchestrator`, the `big` tier uses `orchestrator.planner` and the `middle` and `small` tiers use `orchestrator.executor`. Otherwise every tier uses `model`.
- **User override:** a model the user names explicitly wins for that task.
- **Orchestrator:** opt-in only (user-requested or approved); fits large work needing both planning and multi-step execution, and uses far more tokens than a direct run.

## Resolving a model id

- **Resolver:** `python3 scripts/agy_model.py <tier> [effort]` prints the exact listed id from `agy models` (cached 24 hours in `~/.local/state/agent-usage/agy-models.json`, overridable via `AGY_MODELS_CACHE`).
- **Unresolved:** if the script prints nothing (with one warning line on stderr), omit `--model` so `agy` uses the app's selection.
- **Command:** `agy [--model <resolved-id>] --mode accept-edits -p "<prompt>"`, run in its own worktree. A resolved id already carries its effort: **never pass `--effort`** together with it.

## Tier and effort table

| Tier | Work | Model source | Start effort |
|---|---|---|---|
| big | plan, review | planner (or selected `model` when not on Orchestrator) | effort selected in the app (otherwise `medium`); explicit override always wins |
| middle | general coding | executor family | `medium` |
| middle | multi-file or complex coding | executor family | `high` |
| small | read, search | executor family | `medium` |
| small (testing / run command) | run commands and tests | executor family | `low` |
