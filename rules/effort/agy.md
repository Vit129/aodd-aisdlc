# agy effort mapping

Scope: only for Antigravity (`agy`). Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

## Setting effort

- **Command:** `agy --model <m> --mode accept-edits -p "<prompt>"`, run in its own worktree (for `gemini-4-<family>-<effort>` IDs the effort is baked into `--model`; omit `--effort`).
- **Models:** check the list with `agy models` before use. Names change between releases. `--model` takes the full model id (e.g. `gemini-4-hydrogen-medium`); a bare tier name like `hydrogen` is rejected by the agy companion.

## Tier mapping (customizable)

Which Gemini 4 model fills each `rules/ai-sdlc/delegation.md` tier by default; change the rows to suit. Exact ids (`gemini-4-<family>-<effort>`) come from `agy models`.

| Tier | Model |
|---|---|
| big | Gemini 4 Neon Medium / High (`gemini-4-neon-medium`, `gemini-4-neon-high`) or Carbon (`gemini-4-carbon-*`) — never `neon-low` |
| middle | Gemini 4 Neon (`gemini-4-neon-medium`, `gemini-4-neon-high` — never `low`) |
| small | Gemini 4 Hydrogen (`gemini-4-hydrogen-medium` / `high` for multi-file coding; `gemini-4-hydrogen-low` for quick ops/commands) |

## Start effort

| Work | Who | Start effort | Rules |
|---|---|---|---|
| Planning, architecture, complex logic, review | Gemini 4 Neon (`gemini-4-neon-medium` / `gemini-4-neon-high`) | `medium` / `high` | plans and reviews; never `low`, never skips Gate 1/2 |
| Coding / implementation handed to `agy` | Gemini 4 Hydrogen (`gemini-4-hydrogen-medium`, `gemini-4-hydrogen-high` for multi-file) | `medium` (`high` for multi-file) | in its own worktree; commits, never pushes; main reviews the diff before Done |
| Deploy, release, and quick git/ops (`commit`, `push`, `merge`, `make start`) | Gemini 4 Hydrogen (`gemini-4-hydrogen-low`) | `low` | runs approved release, deploy, and ops commands; publish/irreversible actions require CEO approval |
