# agy effort mapping

Scope: only for Antigravity (`agy`). Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder.

Before writing any prompt or dispatching to `agy` or a Gemini model, read `rules/gemini-prompting.md` in full.

## Setting effort

- **Command:** `agy --model <m> --mode accept-edits -p "<prompt>"`, run in its own worktree (for `gemini-4-<family>-<effort>` IDs the effort is baked into `--model`; omit `--effort`).
- **Models:** check the list with `agy models` before use. Names change between releases. `--model` takes the full model id (e.g. `gemini-4-hydrogen-medium`); a bare tier name like `hydrogen` is rejected by the agy companion.

## Tier mapping (customizable)

Which Gemini 4 model fills each `rules/ai-sdlc/delegation.md` tier by default; change the rows to suit. Exact ids (`gemini-4-<family>-<effort>`) come from `agy models`.

| Tier | Model |
|---|---|
| big | Gemini 4 Neon Medium / High (`gemini-4-neon-medium`, `gemini-4-neon-high`) or Carbon (`gemini-4-carbon-*`) |
| middle | Gemini 4 Neon (`gemini-4-neon-*`) |
| small | Gemini 4 Hydrogen Medium / Low (`gemini-4-hydrogen-medium`, `gemini-4-hydrogen-low`) |

## Start effort

| Work | Who | Start effort | Rules |
|---|---|---|---|
| Planning, architecture, review | Gemini 4 Neon (`gemini-4-neon-medium` / `gemini-4-neon-high`) | `medium` / `high` | plans and reviews; never skips Gate 1/2 |
| Coding / implementation handed to `agy` | Gemini 4 Hydrogen (`gemini-4-hydrogen-medium`) | `medium` | in its own worktree; commits, never pushes; main reviews the diff before Done |
| Deploy, release, and git ops (`commit`, `push`, `merge`, `make start`) | Gemini 4 Hydrogen (`gemini-4-hydrogen-low`) | `low` | runs approved release, deploy, and ops commands; publish/irreversible actions require CEO approval |
