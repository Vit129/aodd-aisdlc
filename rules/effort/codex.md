# Codex effort mapping

Scope: only for Codex. Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

## Setting effort

- **Config file:** `model_reasoning_effort = "<level>"` in `~/.codex/config.toml`. The key name is confirmed by a working user config.
- **Per run:** `codex exec -m <m> -c model_reasoning_effort=<level>`.
- **Stdin:** a background `codex exec` run needs `</dev/null` so it cannot hang waiting on stdin (see `docs/codex.md`).

## Start effort

| Work | Who | Start effort | Rules |
|---|---|---|---|
| Second opinion, rescue, or an independent check from another family | Codex (`codex:rescue` or `codex exec`) | `low` | returns a diff or findings; main reviews before anything is reported |

## Tier mapping (customizable)

Which Codex model fills each `rules/ai-sdlc/delegation.md` tier; change the rows to suit.

| Tier | Codex | Does |
|---|---|---|
| big | `sol` | main session: always plans first, reviews every diff |
| middle | `terra` | writes the execution brief from the plan; does a very easy change itself |
| small | `luna` | executes the brief (code included), search, lookup, summaries and all command runs (list in `rules/ai-sdlc/delegation.md`) |

Delegate with `spawn_agent` (model per the table, effort per the ladder).
