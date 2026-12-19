# Codex effort mapping

Scope: only for Codex. Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

## Setting effort

- **Config file:** `model_reasoning_effort = "<level>"` in `~/.codex/config.toml`. The key name is confirmed by a working user config.
- **Per run:** `codex exec -m <m> -c model_reasoning_effort=<level>`.
- **Stdin:** a background `codex exec` run needs `</dev/null` so it cannot hang waiting on stdin (see `docs/codex.md`).

## Start effort and tier mapping

Both live in `rules/effort/models.json` (customizable there, nowhere else): `tools.codex` names the model per tier, `work` the start effort per kind of work, and `exceptions.second-opinion.codex` the start effort of a second opinion, rescue, or an independent check from another family (`codex:rescue` or `codex exec`; it returns a diff or findings, and main reviews before anything is reported). Read them with `python3 scripts/model_policy.py resolve --tool codex --work <work>`.

Delegate with `spawn_agent` (model and effort from that command, effort per the ladder).
