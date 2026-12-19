"""Resolve an Antigravity (agy) model id from the user's app selection and a tier/effort pair.

CLI:
    python3 scripts/agy_model.py <tier> [effort]

Prints the exact listed model id from `agy models`, or prints nothing (exit 0) when unresolved
(with one warning line on stderr). Never raises. Library: resolve(tier, effort) -> id or None;
resolve_ex(tier, effort, default_effort) -> Resolution(status ok|vanished|unavailable|error).

Contract:
1. Reads ~/.gemini/antigravity-cli/settings.json (override: AGY_SETTINGS_PATH).
2. Role per tier comes from rules/effort/models.json (tools.agy: app:planner / app:executor). With an
   "Orchestrator" selection the role reads orchestrator.planner / orchestrator.executor; otherwise `model`.
3. Effort: explicit argument when given. Otherwise a `big` tier keeps the effort in the app label, else
   `default_effort`; every other tier uses `default_effort`. Without `default_effort` the policy's tier
   default (scripts/model_policy.py) applies.
4. Lists models via `agy models` (lines `id<TAB>label`), cached 24h in
   ~/.local/state/agent-usage/agy-models.json (override: AGY_MODELS_CACHE), written atomically.
   An empty or failed listing is "unavailable": never "vanished", never cached, never touches the state.
   A selected family, or a selected version newer than any listed one, missing from a cached list triggers one refresh (cache bypassed) before anything is decided.
5. Family = label without effort suffix and standalone version numbers, lowercased. Among listed entries of
   the selected family the highest version wins (numeric: 4.10 > 4.9; read from the label, else the id),
   unless the selected label's own version is newer than any listed (then "vanished": no silent downgrade),
   then the requested effort, else the nearest lower, else the first listed for that version.
6. Family changes: the families of every vendor seen are remembered ($AODD_STATE/agy-families.json; the first
   run records silently). A new family (same vendor as the selection = first word; no "Orchestrator" entries;
   not already selected in the app) or a selected family that is gone writes $AODD_STATE/agy-pending-choice.json with a ready-to-show message; resolving continues on
   the current selection. A gone family is status "vanished". `choices` / `choose` (model_policy.py) answer.
"""
from __future__ import annotations

import importlib.util
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from typing import NamedTuple
from pathlib import Path

TIERS = ("big", "middle", "small")
EFFORTS = ("low", "medium", "high", "xhigh", "max")
CACHE_TTL_SECONDS = 24 * 60 * 60
DEFAULT_SETTINGS_PATH = Path.home() / ".gemini" / "antigravity-cli" / "settings.json"
DEFAULT_CACHE_PATH = Path.home() / ".local" / "state" / "agent-usage" / "agy-models.json"
EFFORT_SUFFIX_RE = re.compile(r"\s*\((low|medium|high|xhigh|max)\)\s*$", re.I)
ID_VERSION_RE = re.compile(r"(?<![a-z\d])\d+(?:[-._]\d+)*(?![a-z\d])", re.I)
VERSION_TOKEN_RE = re.compile(r"(?<!\S)\d+(?:\.\d+)*(?!\S)")
WHITESPACE_RE = re.compile(r"\s+")


def _warn(msg: str) -> None:
    try:
        print(f"agy_model: warning: {msg}", file=sys.stderr)
    except OSError:
        pass


def _settings_path() -> Path:
    raw = os.environ.get("AGY_SETTINGS_PATH", "").strip()
    return Path(raw).expanduser() if raw else DEFAULT_SETTINGS_PATH


def _cache_path() -> Path:
    raw = os.environ.get("AGY_MODELS_CACHE", "").strip()
    return Path(raw).expanduser() if raw else DEFAULT_CACHE_PATH


def _split_label(label: str) -> tuple[str, str | None]:
    """Split a display label into (lowercased family without trailing effort, effort or None)."""
    text = label.strip()
    match = EFFORT_SUFFIX_RE.search(text)
    if match:
        family = text[:match.start()]
        effort = match.group(1).lower()
    else:
        family = text
        effort = None
    return WHITESPACE_RE.sub(" ", family.lower()).strip(), effort


def _normalize_family(raw_family: str) -> str:
    """Drop standalone version numbers and collapse whitespace."""
    return WHITESPACE_RE.sub(" ", VERSION_TOKEN_RE.sub(" ", raw_family)).strip()


def _parse_models_output(text: str) -> list[dict[str, str]]:
    models: list[dict[str, str]] = []
    for line in text.splitlines():
        if "\t" not in line:
            continue
        model_id, label = line.split("\t", 1)
        model_id, label = model_id.strip(), label.strip()
        if model_id and label:
            models.append({"id": model_id, "label": label})
    return models


def _read_cache(path: Path, now: float) -> list[dict[str, str]] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(data, dict):
        return None
    at = data.get("at")
    models = data.get("models")
    if isinstance(at, bool) or not isinstance(at, (int, float)):
        return None
    if not (0 <= now - at < CACHE_TTL_SECONDS):
        return None
    if not isinstance(models, list) or not models:
        return None
    cleaned: list[dict[str, str]] = []
    for item in models:
        if not isinstance(item, dict):
            return None
        mid, label = item.get("id"), item.get("label")
        if not isinstance(mid, str) or not isinstance(label, str) or not mid.strip() or not label.strip():
            return None
        cleaned.append({"id": mid.strip(), "label": label.strip()})
    return cleaned


def _write_cache(path: Path, models: list[dict[str, str]], now: float) -> None:
    tmp_path: Path | None = None
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        payload = json.dumps({"at": int(now), "models": models}, ensure_ascii=False)
        fd, tmp_name = tempfile.mkstemp(prefix=".agy-models-", suffix=".tmp", dir=str(path.parent))
        tmp_path = Path(tmp_name)
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(payload)
        os.replace(tmp_path, path)
    except OSError:
        if tmp_path is not None:
            try:
                tmp_path.unlink(missing_ok=True)
            except OSError:
                pass


def list_models() -> list[dict[str, str]] | None:
    return _listing(False)[0]


def _listing(refresh: bool) -> tuple[list[dict[str, str]] | None, bool]:
    """(models, fetched now). The 24h cache is used unless `refresh`; a failed or empty fetch is (None, True) and writes nothing."""
    cache = _cache_path()
    now = time.time()
    cached = None if refresh else _read_cache(cache, now)
    if cached is not None:
        return cached, False
    agy_bin = os.environ.get("AGY_BIN", "").strip() or "agy"
    try:
        proc = subprocess.run(
            [agy_bin, "models"],
            capture_output=True,
            text=True,
            stdin=subprocess.DEVNULL,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        _warn(f"could not run '{agy_bin} models': {exc}")
        return None, True
    if proc.returncode != 0:
        err = proc.stderr.strip().splitlines()
        detail = f": {err[-1]}" if err else f" (exit {proc.returncode})"
        _warn(f"'{agy_bin} models' failed{detail}")
        return None, True
    models = _parse_models_output(proc.stdout)
    if not models:
        _warn(f"'{agy_bin} models' returned no parseable models")
        return None, True
    _write_cache(cache, models, now)
    return models, True


class ChoiceError(Exception):
    """`choices` / `choose` cannot continue; the message is one line."""


class Resolution(NamedTuple):
    model_id: str | None
    status: str  # ok | vanished (selected family no longer listed) | unavailable (could not list models) | error
    message: str = ""
    effort: str | None = None  # the effort that was asked for
    effort_source: str | None = None  # explicit | app | policy


def _policy():
    spec = importlib.util.spec_from_file_location("model_policy", Path(__file__).with_name("model_policy.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _state_dir() -> Path:
    spec = importlib.util.spec_from_file_location("_aodd_paths", Path(__file__).resolve().parent.parent / "hooks" / "_aodd_paths.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.state()


def _read_json(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def _write_json(path: Path, data: dict, mode: int | None = None) -> bool:
    tmp: Path | None = None
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        fd, name = tempfile.mkstemp(prefix=f".{path.name}-", suffix=".tmp", dir=str(path.parent))
        tmp = Path(name)
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
        if mode is not None:
            os.chmod(tmp, mode)
        os.replace(tmp, path)
        return True
    except OSError:
        if tmp is not None:
            tmp.unlink(missing_ok=True)
        return False


# ---- families ---------------------------------------------------------------------------------

def family_key(label: str) -> str:
    return _normalize_family(_split_label(label)[0])


def family_display(label: str) -> str:
    text = EFFORT_SUFFIX_RE.sub("", label.strip())
    return WHITESPACE_RE.sub(" ", VERSION_TOKEN_RE.sub(" ", text)).strip()


def _vendor(label: str) -> str:
    parts = label.strip().lower().split()
    return parts[0] if parts else ""


def _version(label: str, model_id: str) -> tuple[int, ...]:
    """Version from the label first, else from the id ("4-10" or "4.10" is (4, 10)); () when neither has one."""
    raw = _split_label(label)[0]
    found = VERSION_TOKEN_RE.search(raw)
    if found:
        return tuple(int(n) for n in found.group().split("."))
    # shortcut: the first number run in the id is the version (a date stamp before it would fool this); upgrade when a listed id carries one
    found = ID_VERSION_RE.search(model_id)
    return tuple(int(n) for n in re.split(r"[-._]", found.group())) if found else ()


def _family_entries(key: str, models: list[dict[str, str]]) -> list[tuple[tuple[int, ...], str | None, dict[str, str]]]:
    """Entries of one family at its highest version: (version, effort, model)."""
    rows = [(_version(m["label"], m["id"]), _split_label(m["label"])[1], m) for m in models if family_key(m["label"]) == key]
    if not rows:
        return []
    best = max(r[0] for r in rows)
    return [r for r in rows if r[0] == best]


def _match(label: str, effort: str, models: list[dict[str, str]]) -> dict[str, str] | None:
    key = family_key(label)
    rows = _family_entries(key, models) if key else []
    for _, item_effort, m in rows:
        if item_effort == effort:
            return m
    want = EFFORTS.index(effort)
    lower = [(EFFORTS.index(e), m) for _, e, m in rows if e in EFFORTS and EFFORTS.index(e) < want]
    if lower:
        return max(lower, key=lambda pair: pair[0])[1]
    return rows[0][2] if rows else None


def _families(models: list[dict[str, str]], vendors: set[str] | None = None) -> dict[str, str]:
    """key -> display name of the listed families (no Orchestrator entries; only these vendors when given)."""
    out: dict[str, str] = {}
    for m in models:
        label = m["label"]
        if label.startswith("Orchestrator") or (vendors is not None and _vendor(label) not in vendors):
            continue
        out.setdefault(family_key(label), family_display(label))
    return out


# ---- selection (the app's settings file) ---------------------------------------------------------

def _read_settings() -> dict:
    path = _settings_path()
    try:
        settings = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ChoiceError(f"cannot read settings at {path}: {exc}") from None
    if not isinstance(settings, dict):
        raise ChoiceError(f"invalid settings format at {path}")
    return settings


def _selection(settings: dict) -> dict:
    """{"mode": "orchestrator", "planner", "executor"} or {"mode": "single", "model"}; labels as stored."""
    label = settings.get("model")
    if not isinstance(label, str) or not label.strip():
        raise ChoiceError(f"missing 'model' in settings at {_settings_path()}")
    label = label.strip()
    if not label.startswith("Orchestrator"):
        return {"mode": "single", "model": label}
    orch = settings.get("orchestrator") if isinstance(settings.get("orchestrator"), dict) else {}
    sel = {"mode": "orchestrator"}
    for role in ("planner", "executor"):
        value = orch.get(role)
        sel[role] = value.strip() if isinstance(value, str) and value.strip() else None
    return sel


def _labels(sel: dict) -> list[str]:
    return [v for k, v in sel.items() if k != "mode" and v]


# ---- remembered families and the pending choice -----------------------------------------------------

def _command(*args: str) -> str:
    return " ".join(["python3", shlex.quote(str(Path(__file__).resolve().with_name("model_policy.py"))), *args])


def _message(sel: dict, available: list[str], new: list[str], gone: list[str]) -> str:
    head = []
    if new:
        head.append(f"New family: {', '.join(new)}.")
    if gone:
        head.append(f"Selected model no longer listed: {', '.join(gone)}.")
    if sel["mode"] == "orchestrator":
        cur = f'planner "{sel.get("planner") or "-"}", executor "{sel.get("executor") or "-"}"'
        pick = _command("choose", "--planner", '"<family>"', "--executor", '"<family>"')
    else:
        cur = f'model "{sel["model"]}"'
        pick = _command("choose", "--model", '"<family>"')
    lines = ["agy model families changed. " + " ".join(head), f"Current: {cur}.", f"Available: {', '.join(available)}.",
             f"Choose (keeps each effort): {pick}"]
    if not gone:
        lines.append(f"Keep the current selection and stop asking about these families: {_command('choose', '--keep')}")
    return "\n".join(lines)


def _vkey(version: tuple[int, ...]) -> tuple[int, ...]:
    """5 and 5.0 are the same version: drop trailing zeros before comparing."""
    v = list(version)
    while v and v[-1] == 0:
        v.pop()
    return tuple(v)


def _label_gone(label: str, models: list[dict[str, str]]) -> str | None:
    """Why the selected label no longer fits the listing, or None. A label with a version needs a listed
    version at least as new: otherwise the answer would be a silent downgrade."""
    key = family_key(label)
    rows = _family_entries(key, models)
    if not rows:
        return family_display(label)
    wanted = _version(label, "")  # the label's own number only
    if wanted and _vkey(rows[0][0]) < _vkey(wanted):
        return f"{family_display(label)} {'.'.join(map(str, wanted))} (newest listed: {'.'.join(map(str, rows[0][0])) or 'unversioned'})"
    return None


def _listing_with(labels: list[str], extra_keys: set[str] = frozenset(),
                  need: list[str] | None = None) -> tuple[list[dict[str, str]] | None, bool]:
    """(models, trusted). The cached listing is refreshed once (cache bypassed) when it lacks a selected family or
    version, or a family in `extra_keys`. A refresh that fails or is empty gives (None, False): never "gone".
    Exception: when `need` (the labels the answer depends on) still fit the cached list, that list is returned
    untrusted (trusted False): resolve with it, but write no state."""
    models, fetched = _listing(False)
    if models is None:
        return None, False
    if fetched:
        return models, True
    lacking = lambda ms, labs: any(_label_gone(l, ms) for l in labs) or not set(extra_keys) <= set(_families(ms))
    if not lacking(models, labels):
        return models, True
    fresh, _ = _listing(True)
    if fresh is not None:
        return fresh, True
    return (models, False) if need is not None and not lacking(models, need) else (None, False)


def sync_families(models: list[dict[str, str]], sel: dict) -> dict | None:
    """Compare the listing with the remembered families; write or clear the pending choice. Returns it, or None.
    Families of every vendor are remembered (never Orchestrator entries). Only a family that is new, not selected
    in the app, and shares a vendor with the selection is asked about. A selected family counts as answered;
    a new family of another vendor is recorded as known silently (simpler than asking when that vendor is selected later)."""
    labels = _labels(sel)
    vendors = {_vendor(l) for l in labels}
    selected = {family_key(l) for l in labels}
    now = _families(models)
    state = _state_dir()
    saved = _read_json(state / "agy-families.json")
    remembered = saved.get("families") if isinstance(saved, dict) and isinstance(saved.get("families"), dict) else None
    if remembered is None:  # first run: record the current list, ask about nothing
        _write_json(state / "agy-families.json", {"families": now})
        remembered = now
    else:
        grown = {**remembered, **{k: n for k, n in now.items() if k not in remembered and (k in selected or _vendor(n) not in vendors)}}
        if grown != remembered:
            _write_json(state / "agy-families.json", {"families": grown})
            remembered = grown
    new = [name for key, name in now.items() if key not in remembered]
    gone = [g for g in (_label_gone(l, models) for l in labels) if g]
    pending_path = state / "agy-pending-choice.json"
    if not new and not gone:
        pending_path.unlink(missing_ok=True)
        return None
    available = sorted(set(now.values()))
    pending = {"new": new, "vanished": gone, "available": available, "message": _message(sel, available, new, gone)}
    _write_json(pending_path, pending)
    return pending


def vanished_message() -> str | None:
    """The pending choice's message when the selected family is gone (read from state; runs nothing), else None."""
    pending = _read_json(_state_dir() / "agy-pending-choice.json")
    return pending.get("message") if isinstance(pending, dict) and pending.get("vanished") else None


def _remember(models: list[dict[str, str]], sel: dict) -> None:
    state = _state_dir()
    _write_json(state / "agy-families.json", {"families": _families(models)})
    (state / "agy-pending-choice.json").unlink(missing_ok=True)


# ---- resolve ------------------------------------------------------------------------------------------

def resolve_ex(tier: str, effort: str | None = None, default_effort: str | None = None) -> Resolution:
    """Resolve an exact model id for (tier, effort). Never raises; see Resolution.status."""
    try:
        tier_key = (tier or "").strip().lower()
        if tier_key not in TIERS:
            return _fail("error", f"invalid tier {tier!r} (expected one of {', '.join(TIERS)})")
        explicit = str(effort).strip().lower() if effort is not None and str(effort).strip() else None
        if explicit is not None and explicit not in EFFORTS:
            return _fail("error", f"invalid effort {effort!r} (expected one of {', '.join(EFFORTS)})")
        policy_mod = _policy()
        try:
            policy = policy_mod.load_policy()
        except policy_mod.PolicyError as exc:
            return _fail("error", str(exc))
        role = policy["tools"]["agy"][tier_key].removeprefix("app:")
        if role not in ("planner", "executor"):
            return _fail("error", f"models.json: tools.agy.{tier_key} must be app:planner or app:executor")
        base = default_effort or policy_mod.tier_default_effort(policy, tier_key)
        try:
            sel = _selection(_read_settings())
        except ChoiceError as exc:
            return _fail("error", str(exc))
        label = sel.get("model") if sel["mode"] == "single" else sel.get(role)
        if not label:
            return _fail("error", f"missing 'orchestrator.{role}' in settings at {_settings_path()}")
        label_effort = _split_label(label)[1]
        if explicit:
            target, source = explicit, "explicit"
        elif tier_key == "big" and label_effort in EFFORTS:
            target, source = label_effort, "app"
        else:
            target, source = base, "policy"
        models, trusted = _listing_with(_labels(sel), need=[label])
        if not models:  # failed or empty listing: say so, touch nothing
            return Resolution(None, "unavailable", "agy models could not be listed", target, source)
        pending = sync_families(models, sel) if trusted else None
        found = None if _label_gone(label, models) else _match(label, target, models)
        if found is None:
            msg = pending["message"] if pending else f"model family for {label!r} not found in agy models list"
            _warn(msg.splitlines()[0])
            return Resolution(None, "vanished", msg, target, source)
        return Resolution(found["id"], "ok", "", target, source)
    except Exception as exc:  # contract: never raise
        return _fail("error", f"unexpected error: {exc}")


def _fail(status: str, msg: str) -> Resolution:
    _warn(msg)
    return Resolution(None, status, msg)


def resolve(tier: str, effort: str | None = None) -> str | None:
    """Resolve an exact model id from `agy models` for (tier, effort), or None on failure."""
    return resolve_ex(tier, effort).model_id


# ---- choices / choose -------------------------------------------------------------------------------

def _current(extra_keys: set[str] = frozenset()) -> tuple[dict, dict, list[dict[str, str]]]:
    settings = _read_settings()
    sel = _selection(settings)
    models, _ = _listing_with(_labels(sel), set(extra_keys))
    if not models:
        raise ChoiceError("agy models could not be listed; nothing changed")
    return settings, sel, models


def choices() -> dict:
    """Current selection, available families, what is new or gone, and the command to choose."""
    _, sel, models = _current()
    pending = sync_families(models, sel) or {"new": [], "vanished": []}
    available = sorted(_families(models).values())
    flag = "--planner/--executor" if sel["mode"] == "orchestrator" else "--model"
    message = pending.get("message") or "\n".join([
        f"No family change pending. Available: {', '.join(available)}.",
        f"Change the selection: {_command('choose', flag.split('/')[0] if sel['mode'] == 'orchestrator' else flag, chr(34) + '<family>' + chr(34))}"])
    return {**sel, "current": {k: v for k, v in sel.items() if k != "mode"}, "available": available, "new": pending["new"],
            "vanished": pending["vanished"], "command": _command("choose", *(["--planner", '"<family>"', "--executor", '"<family>"'] if sel["mode"] == "orchestrator" else ["--model", '"<family>"'])),
            "message": message}


def _label_for(key: str, effort: str | None, models: list[dict[str, str]]) -> str:
    rows = _family_entries(key, models)
    if effort in EFFORTS:
        return _match(rows[0][2]["label"], effort, models)["label"]
    return EFFORT_SUFFIX_RE.sub("", rows[0][2]["label"])


def choose(planner: str | None = None, executor: str | None = None, model: str | None = None,
           effort: str | None = None, keep: bool = False) -> str:
    """Record the user's answer in the app settings (only the needed keys), or keep the current selection."""
    settings, sel, models = _current({family_key(n) for n in (planner, executor, model) if n})
    listed = _families(models)
    if keep:
        if planner or executor or model or effort:
            raise ChoiceError("--keep cannot be combined with another option")
        gone = [g for g in (_label_gone(l, models) for l in _labels(sel)) if g]
        if gone:
            raise ChoiceError(f"cannot keep {', '.join(gone)}: no longer listed; choose a family")
        _remember(models, sel)
        return "kept the current selection; these families will not be asked about again"
    wanted = {"planner": planner, "executor": executor, "model": model}
    given = {k: v for k, v in wanted.items() if v}
    if not given:
        raise ChoiceError("give --planner and/or --executor (Orchestrator selected), --model (single model) or --keep")
    if sel["mode"] == "orchestrator" and "model" in given:
        raise ChoiceError("an Orchestrator is selected: use --planner / --executor")
    if sel["mode"] == "single" and given.keys() != {"model"}:
        raise ChoiceError("a single model is selected: use --model")
    new_labels: dict[str, str] = {}
    for field, name in given.items():
        key = family_key(name)
        if key not in listed:
            raise ChoiceError(f"unknown family {name!r}; available: {', '.join(sorted(listed.values()))}")
        old = sel.get(field)
        new_labels[field] = _label_for(key, effort or (_split_label(old)[1] if old else None), models)
    path = _settings_path()
    updated = json.loads(json.dumps(settings))
    if sel["mode"] == "single":
        updated["model"] = new_labels["model"]
    else:
        orch = updated.setdefault("orchestrator", {})
        if not isinstance(orch, dict):
            raise ChoiceError(f"'orchestrator' in {path} is not an object")
        orch.update(new_labels)
    try:
        mode = path.stat().st_mode & 0o7777
        shutil.copy2(path, path.with_name(path.name + ".aodd-bak"))
    except OSError as exc:
        raise ChoiceError(f"cannot back up {path}: {exc}") from None
    if not _write_json(path, updated, mode):
        raise ChoiceError(f"cannot write {path}")
    _remember(models, _selection(updated))
    return "selected " + ", ".join(f"{k}: {v}" for k, v in new_labels.items()) + f" (backup: {path.name}.aodd-bak)"


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if not (1 <= len(args) <= 2):
        print("usage: agy_model.py <tier> [effort]", file=sys.stderr)
        return 2
    tier = args[0]
    effort = args[1] if len(args) == 2 else None
    model_id = resolve(tier, effort)
    if model_id:
        print(model_id)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
