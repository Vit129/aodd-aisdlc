# agy effort mapping

Scope: only for Antigravity (`agy`). Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

## Where the model and effort come from

- **Defaults:** `rules/effort/models.json` (work -> tier + effort, tier -> `app:planner` or `app:executor`). Read it with `python3 scripts/model_policy.py resolve --tool agy --work <work>`; do not copy its values into other files. Exception, also in that file: a `big` tier without an explicit effort uses the effort selected in the app, else the work's effort.
- **App selection:** the model comes from what the user selected in `~/.gemini/antigravity-cli/settings.json` (`AGY_SETTINGS_PATH` overrides the path). Do not hardcode model family names or ids.
- **Planner/executor rule:** when `model` starts with `Orchestrator`, `app:planner` uses `orchestrator.planner` and `app:executor` uses `orchestrator.executor`. Otherwise every tier uses `model`.
- **User override:** a model or effort the user names explicitly wins for that task, each independently. A full model id is never changed.
- **Orchestrator:** opt-in only (user-requested or approved); fits large work needing both planning and multi-step execution, and uses far more tokens than a direct run.

## Newer versions and new families

- **Same family, newer version:** the newest listed version of the selected family is used at the same effort, with no question. Versions compare numerically (4.10 is newer than 4.9); the number is read from the label, else from the id.
- **New family, or the selected family (or a newer version than any listed) is gone:** the system keeps the current selection, shows the choices and asks. `python3 scripts/model_policy.py choices` shows them; `choose --planner <family> --executor <family>` (or `--model <family>`) records the answer, `choose --keep` keeps the current one and stops asking about the families now listed.
- **Unattended runs:** `model_policy.py resolve` exits `3` when the selected family is gone; the caller fails with the message it printed.

## Resolving a model id

- **Resolver:** `python3 scripts/agy_model.py <tier> [effort]` prints the exact listed id from `agy models` (cached 24 hours in `~/.local/state/agent-usage/agy-models.json`, overridable via `AGY_MODELS_CACHE`).
- **Unresolved:** if the script prints nothing (with one warning line on stderr), omit `--model` so `agy` uses the app's selection.
- **Command:** `agy [--model <resolved-id>] --mode accept-edits -p "<prompt>"`, run in its own worktree. A resolved id already carries its effort: **never pass `--effort`** together with it.
