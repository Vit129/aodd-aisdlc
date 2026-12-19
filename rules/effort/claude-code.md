# Claude Code effort syntax

Scope: Claude Code only. Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder. This file only says how levels are set on Claude.

## Tier mapping (customizable)

Default models for the tiers in `rules/ai-sdlc/delegation.md`. Edit this table to use other models.

| Tier | Model |
|---|---|
| big | Opus or the main session; advisor (opt-in, opinion only) |
| middle | Sonnet subagent |
| small | Haiku subagent |

## Setting effort

- **Subagent call:** `Agent(model: "<haiku|sonnet|opus>", effort: "<low|medium|high|xhigh|max>")`. Set both on every call, so the
  subagent does not inherit the session's setting.
- **Main session:** the session's own effort and model, picked by the user. The ladder does not change it.
- **Advisor:** opinion only, does no work; opt-in on user request or approved suggestion (see `rules/ai-sdlc/delegation.md`).

## Start effort

| Work | Model | Start effort |
|---|---|---|
| Plan, review | Opus or the main session | `medium` |
| General coding | Sonnet subagent | `medium` |
| Multi-file or complex coding | Sonnet subagent | `high` |
| Read, search | Haiku subagent (`small`) | `medium` (`high` when it spans many files or needs interpretation) |
| Testing / run command | Haiku subagent (`small (testing / run command)`) | `low` |
