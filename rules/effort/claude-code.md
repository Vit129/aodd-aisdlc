# Claude Code effort syntax

Scope: Claude Code only. Ladder rules: `rules/ai-sdlc/delegation.md` § Effort ladder. This file only says how levels are set on Claude.

## Tier mapping and start effort

Both live in `rules/effort/models.json` (customizable there, nowhere else): which model fills each tier and the start effort per kind of work. Read them with `python3 scripts/model_policy.py resolve --tool claude --work <work>`; the `advisor` (opt-in, opinion only) uses the `big` tier.

## Setting effort

- **Subagent call:** `Agent(model: "<alias from models.json>", effort: "<low|medium|high|xhigh|max>")`. Set both on every call, so the
  subagent does not inherit the session's setting.
- **Main session:** the session's own effort and model, picked by the user. The ladder does not change it.
- **Advisor:** opinion only, does no work; opt-in on user request or approved suggestion (see `rules/ai-sdlc/delegation.md`).
