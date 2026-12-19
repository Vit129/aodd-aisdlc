#!/usr/bin/env python3
"""Default tier, model and effort for delegated work: one policy file, read by every hook and script.

Policy file: rules/effort/models.json (env AODD_MODELS_FILE overrides the path; the same relative layout
exists in the repo and in an installed home). Schema 1: work -> tier + effort, tools -> model per tier.

CLI:
    model_policy.py resolve --tool claude|agy|codex (--work W | --tier T) [--model M] [--effort E] [--json]
    model_policy.py choices [--json]
    model_policy.py choose (--planner FAMILY [--executor FAMILY] | --executor FAMILY | --model FAMILY | --keep) [--effort E]

Override order: an explicit --model / --effort wins, each independently; the other comes from the policy.
An explicit full model id is never changed.

Exit codes: 0 ok, 1 error (one line on stderr: policy missing/corrupt/unsupported, bad value),
2 usage, 3 the selected agy family is no longer listed (message and choices on stderr; unattended
callers fail with it; `resolve --json` still prints the result with model null).
State (under $AODD_STATE, default $AODD_HOME/state): agy-families.json, agy-pending-choice.json.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

EFFORTS = ("low", "medium", "high", "xhigh", "max")
TIERS = ("big", "middle", "small")
TOOLS = ("claude", "agy", "codex")
SCHEMA = 1
EXIT_OK, EXIT_ERROR, EXIT_USAGE, EXIT_VANISHED = 0, 1, 2, 3


class PolicyError(Exception):
    """The policy file cannot be used; the message is one line."""


def policy_path() -> Path:
    raw = os.environ.get("AODD_MODELS_FILE", "").strip()
    return Path(raw).expanduser() if raw else Path(__file__).resolve().parent.parent / "rules" / "effort" / "models.json"


def load_policy(path: Path | None = None) -> dict:
    path = path or policy_path()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise PolicyError(f"cannot read model policy {path}: {str(exc).splitlines()[0] if str(exc) else type(exc).__name__}") from None
    if not isinstance(data, dict):
        raise PolicyError(f"model policy {path} is not a JSON object")
    if isinstance(data.get("schema"), bool) or data.get("schema") != SCHEMA:
        raise PolicyError(f"model policy {path}: unsupported schema {data.get('schema')!r} (this script reads schema {SCHEMA})")
    work, tools = data.get("work"), data.get("tools")
    if not isinstance(work, dict) or not work:
        raise PolicyError(f"model policy {path}: missing 'work'")
    for name, entry in work.items():
        if not isinstance(entry, dict) or entry.get("tier") not in TIERS or entry.get("effort") not in EFFORTS:
            raise PolicyError(f"model policy {path}: work {name!r} needs a tier ({'/'.join(TIERS)}) and an effort ({'/'.join(EFFORTS)})")
    if not isinstance(tools, dict):
        raise PolicyError(f"model policy {path}: missing 'tools'")
    for tool in TOOLS:
        row = tools.get(tool)
        if not isinstance(row, dict) or any(not isinstance(row.get(t), str) or not row[t].strip() for t in TIERS):
            raise PolicyError(f"model policy {path}: tools.{tool} needs a model for each tier")
    return data


def tier_default_effort(policy: dict, tier: str) -> str:
    """Effort of the first kind of work listed for the tier (plan, code, read)."""
    for entry in policy["work"].values():
        if entry["tier"] == tier:
            return entry["effort"]
    raise PolicyError(f"model policy has no work for tier {tier!r}")


def work_effort(work: str, policy: dict | None = None) -> str:
    policy = policy or load_policy()
    if work not in policy["work"]:
        raise PolicyError(f"unknown work {work!r} (known: {', '.join(policy['work'])})")
    return policy["work"][work]["effort"]


def _check_effort(effort: str | None) -> str | None:
    effort = (effort or "").strip().lower() or None
    if effort is not None and effort not in EFFORTS:
        raise PolicyError(f"invalid effort {effort!r} (expected one of {', '.join(EFFORTS)})")
    return effort


def resolve(tool: str, work: str | None = None, tier: str | None = None, model: str | None = None,
            effort: str | None = None, policy: dict | None = None) -> dict:
    """tool, work, tier, model, effort and per-field source. Raises PolicyError.
    agy: model is the listed id for the app's selection, or None when it cannot be resolved (omit --model);
    `status` is "vanished" (with `message`) when the selected family is no longer listed."""
    if tool not in TOOLS:
        raise PolicyError(f"unknown tool {tool!r} (expected one of {', '.join(TOOLS)})")
    if (work is None) == (tier is None):
        raise PolicyError("give exactly one of work or tier")
    policy = policy or load_policy()
    if work is not None:
        if work not in policy["work"]:
            raise PolicyError(f"unknown work {work!r} (known: {', '.join(policy['work'])})")
        tier, policy_effort = policy["work"][work]["tier"], policy["work"][work]["effort"]
    else:
        if tier not in TIERS:
            raise PolicyError(f"unknown tier {tier!r} (expected one of {', '.join(TIERS)})")
        policy_effort = tier_default_effort(policy, tier)
    effort, model = _check_effort(effort), (model or "").strip() or None
    out = {"tool": tool, "work": work, "tier": tier, "model": model, "effort": effort or policy_effort,
           "source": {"model": "explicit" if model else "policy", "effort": "explicit" if effort else "policy"}}
    if tool != "agy":
        out["model"] = model or policy["tools"][tool][tier]
        return out
    if model:  # a full id is used as given; only the effort may still come from the policy
        return out
    import agy_model  # lazy: agy_model reads this module too
    res = agy_model.resolve_ex(tier, effort, default_effort=policy_effort)
    out.update(model=res.model_id, status=res.status, effort=res.effort or out["effort"])
    out["source"].update(model="app" if res.model_id else "none", effort=res.effort_source or out["source"]["effort"])
    if res.message:
        out["message"] = res.message
    return out


def _fail(msg: str) -> int:
    print(f"model_policy: error: {msg}", file=sys.stderr)
    return EXIT_ERROR


def _cmd_resolve(a) -> int:
    try:
        r = resolve(a.tool, a.work, a.tier, a.model, a.effort)
    except PolicyError as exc:
        return _fail(str(exc))
    if a.as_json:
        print(json.dumps(r))
    else:
        print(f"model={r['model'] or '-'}\neffort={r['effort']}")
    if r.get("status") == "vanished":
        print(r["message"], file=sys.stderr)
        return EXIT_VANISHED
    return EXIT_OK


def _cmd_choices(a) -> int:
    import agy_model
    try:
        ch = agy_model.choices()
    except agy_model.ChoiceError as exc:
        return _fail(str(exc))
    if a.as_json:
        print(json.dumps(ch))
    else:
        print(ch["message"])
    return EXIT_OK


def _cmd_choose(a) -> int:
    import agy_model
    try:
        print(agy_model.choose(planner=a.planner, executor=a.executor, model=a.model, effort=_check_effort(a.effort), keep=a.keep))
    except (agy_model.ChoiceError, PolicyError) as exc:
        return _fail(str(exc))
    return EXIT_OK


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="model_policy.py", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("resolve")
    r.add_argument("--tool", required=True, choices=TOOLS)
    g = r.add_mutually_exclusive_group(required=True)
    g.add_argument("--work")
    g.add_argument("--tier")
    r.add_argument("--model")
    r.add_argument("--effort")
    r.add_argument("--json", action="store_true", dest="as_json")
    r.set_defaults(fn=_cmd_resolve)
    c = sub.add_parser("choices")
    c.add_argument("--json", action="store_true", dest="as_json")
    c.set_defaults(fn=_cmd_choices)
    h = sub.add_parser("choose")
    h.add_argument("--planner")
    h.add_argument("--executor")
    h.add_argument("--model")
    h.add_argument("--effort")
    h.add_argument("--keep", action="store_true")
    h.set_defaults(fn=_cmd_choose)
    a = ap.parse_args(sys.argv[1:] if argv is None else argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    return a.fn(a)


if __name__ == "__main__":
    raise SystemExit(main())
