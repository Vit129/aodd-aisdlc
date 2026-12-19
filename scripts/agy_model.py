#!/usr/bin/env python3
"""Resolve an Antigravity (agy) model id from the user's app selection and a tier/effort pair.

CLI:
    python3 scripts/agy_model.py <tier> [effort]

Prints the exact listed model id from `agy models`, or prints nothing (exit 0) when unresolved
(with one warning line on stderr). Never raises.

Contract:
1. Reads ~/.gemini/antigravity-cli/settings.json (override: AGY_SETTINGS_PATH).
2. If `model` starts with "Orchestrator": big -> orchestrator.planner, middle/small -> orchestrator.executor.
   Otherwise every tier uses `model`.
3. Effort: explicit argument when given. When omitted/None: big keeps the effort in its label (for both
   Orchestrator planner and single-model selections), else medium; middle/small -> medium (pass explicit
   `low` when running commands or tests).
4. Lists models via `agy models` (lines `id<TAB>label`), cached 24h in
   ~/.local/state/agent-usage/agy-models.json (override: AGY_MODELS_CACHE), written atomically.
5. Matches by normalised label (strip trailing `(Effort)`, lowercase, drop standalone version numbers).
   When several listed families match after dropping versions, prefers the exact unnormalised family,
   else the first listed.
6. If the requested effort is not offered by that family, picks the nearest lower effort, else the
   family's first listed entry.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TIERS = ("big", "middle", "small")
EFFORTS = ("low", "medium", "high", "xhigh")
CACHE_TTL_SECONDS = 24 * 60 * 60
DEFAULT_SETTINGS_PATH = Path.home() / ".gemini" / "antigravity-cli" / "settings.json"
DEFAULT_CACHE_PATH = Path.home() / ".local" / "state" / "agent-usage" / "agy-models.json"
EFFORT_SUFFIX_RE = re.compile(r"\s*\((low|medium|high|xhigh)\)\s*$", re.I)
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


def _list_models() -> list[dict[str, str]] | None:
    cache = _cache_path()
    now = time.time()
    cached = _read_cache(cache, now)
    if cached is not None:
        return cached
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
        return None
    if proc.returncode != 0:
        err = proc.stderr.strip().splitlines()
        detail = f": {err[-1]}" if err else f" (exit {proc.returncode})"
        _warn(f"'{agy_bin} models' failed{detail}")
        return None
    models = _parse_models_output(proc.stdout)
    if not models:
        _warn(f"'{agy_bin} models' returned no parseable models")
        return None
    _write_cache(cache, models, now)
    return models


def _load_target_label(tier: str) -> tuple[str | None, bool]:
    """Return (display_label, is_orchestrator)."""
    path = _settings_path()
    try:
        settings = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        _warn(f"cannot read settings at {path}: {exc}")
        return None, False
    if not isinstance(settings, dict):
        _warn(f"invalid settings format at {path}")
        return None, False
    model_label = settings.get("model")
    if not isinstance(model_label, str) or not model_label.strip():
        _warn(f"missing 'model' in settings at {path}")
        return None, False
    model_label = model_label.strip()
    if model_label.startswith("Orchestrator"):
        orch = settings.get("orchestrator")
        role = "planner" if tier == "big" else "executor"
        selected = orch.get(role) if isinstance(orch, dict) else None
        if not isinstance(selected, str) or not selected.strip():
            _warn(f"missing 'orchestrator.{role}' in settings at {path}")
            return None, True
        return selected.strip(), True
    return model_label, False


def _has_version_token(raw_family: str) -> bool:
    return bool(VERSION_TOKEN_RE.search(raw_family))


def _match_model_id(target_label: str, target_effort: str, models: list[dict[str, str]]) -> str | None:
    raw_target, _ = _split_label(target_label)
    norm_target = _normalize_family(raw_target)
    if not norm_target:
        return None
    target_has_ver = _has_version_token(raw_target)

    exact = []
    alias_matches = []
    for item in models:
        raw_fam, item_effort = _split_label(item["label"])
        norm_fam = _normalize_family(raw_fam)
        if raw_fam == raw_target:
            exact.append((raw_fam, item_effort, item["id"]))
        elif norm_fam == norm_target and (target_has_ver != _has_version_token(raw_fam)):
            alias_matches.append((raw_fam, item_effort, item["id"]))

    if exact:
        family_items = exact
    elif alias_matches:
        first_raw = alias_matches[0][0]
        family_items = [p for p in alias_matches if p[0] == first_raw]
    else:
        return None

    for _, item_effort, model_id in family_items:
        if item_effort == target_effort:
            return model_id

    want_idx = EFFORTS.index(target_effort)
    lower = [
        (EFFORTS.index(item_effort), model_id)
        for _, item_effort, model_id in family_items
        if item_effort in EFFORTS and EFFORTS.index(item_effort) < want_idx
    ]
    if lower:
        lower.sort(key=lambda pair: pair[0], reverse=True)
        return lower[0][1]

    return family_items[0][2]


def resolve(tier: str, effort: str | None = None) -> str | None:
    """Resolve an exact model id from `agy models` for (tier, effort), or None on failure."""
    try:
        tier_key = (tier or "").strip().lower()
        if tier_key not in TIERS:
            _warn(f"invalid tier {tier!r} (expected one of {', '.join(TIERS)})")
            return None

        explicit_effort: str | None = None
        if effort is not None and str(effort).strip() != "":
            explicit_effort = str(effort).strip().lower()
            if explicit_effort not in EFFORTS:
                _warn(f"invalid effort {effort!r} (expected one of {', '.join(EFFORTS)})")
                return None

        target_label, _ = _load_target_label(tier_key)
        if not target_label:
            return None

        if explicit_effort is not None:
            target_effort = explicit_effort
        elif tier_key == "big":
            _, label_effort = _split_label(target_label)
            target_effort = label_effort if label_effort in EFFORTS else "medium"
        else:
            target_effort = "medium"

        models = _list_models()
        if not models:
            return None

        model_id = _match_model_id(target_label, target_effort, models)
        if model_id is None:
            _warn(f"model family for {target_label!r} not found in agy models list")
        return model_id
    except Exception as exc:  # contract: never raise
        _warn(f"unexpected error: {exc}")
        return None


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
