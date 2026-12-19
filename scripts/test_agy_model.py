#!/usr/bin/env python3
"""Tests for scripts/agy_model.py using fixtures and env overrides only (no real agy CLI or home files)."""
import importlib.util
import io
import json
import os
import subprocess
import sys
import tempfile
import time
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

for _k in [k for k in os.environ if k.startswith(("AODD_", "AGY_"))]:
    os.environ.pop(_k)
os.environ["AODD_HOME"] = tempfile.mkdtemp()  # family state never touches a real home
os.environ["AGY_BIN"] = "/nonexistent/agy"  # a refresh can never reach a real CLI

spec = importlib.util.spec_from_file_location("agy_model", Path(__file__).with_name("agy_model.py"))
am = importlib.util.module_from_spec(spec)
spec.loader.exec_module(am)

MODELS_TEXT = "\n".join([
    "header line without tab",
    "",
    "gemini-4-neon-medium\tGemini Neon (Medium)",
    "gemini-4-neon-high\tGemini Neon (High)",
    "gemini-helium-low\tGemini Helium (Low)",
    "gemini-helium-medium\tGemini Helium (Medium)",
    "gemini-helium-high\tGemini Helium (High)",
    "gemini-helium-xhigh\tGemini Helium (XHigh)",
    "gemini-4-hydrogen-low\tGemini 4 Hydrogen (Low)",
    "gemini-4-hydrogen-medium\tGemini 4 Hydrogen (Medium)",
    "gemini-4-hydrogen-high\tGemini 4 Hydrogen (High)",
    "gemini-pro-orchestrator-neon\tOrchestrator (Neon)",
])


def set_settings(tmp: Path, data: dict) -> Path:
    p = tmp / "settings.json"
    p.write_text(json.dumps(data), encoding="utf-8")
    os.environ["AGY_SETTINGS_PATH"] = str(p)
    return p


def set_cache(tmp: Path, models: list[dict] | None = None, age: float = 0) -> Path:
    p = tmp / "agy-models.json"
    os.environ["AGY_MODELS_CACHE"] = str(p)
    if models is not None:
        p.write_text(json.dumps({"at": int(time.time() - age), "models": models}), encoding="utf-8")
    elif p.exists():
        p.unlink()
    return p


def call_with_stderr(fn, *args, **kwargs):
    buf = io.StringIO()
    with redirect_stderr(buf):
        res = fn(*args, **kwargs)
    return res, buf.getvalue()


with tempfile.TemporaryDirectory() as td:
    tmp = Path(td)
    cache_path = set_cache(tmp)
    calls = []

    def fake_run(cmd, **kwargs):
        calls.append(cmd)
        return subprocess.CompletedProcess(cmd, 0, stdout=MODELS_TEXT, stderr="")

    # 1. Orchestrator selection: big -> planner (keeps planner label effort), middle/small -> executor
    set_settings(tmp, {
        "model": "Orchestrator (Neon)",
        "orchestrator": {
            "planner": "Gemini 4 Neon (High)",
            "executor": "Gemini Helium (Medium)",
        },
    })
    with patch.object(am.subprocess, "run", fake_run):
        assert am.resolve("big") == "gemini-4-neon-high"  # version stripped: Gemini 4 Neon == Gemini Neon
        assert len(calls) == 1
        assert am.resolve("big", "medium") == "gemini-4-neon-medium"
        assert am.resolve("middle") == "gemini-helium-medium"
        assert am.resolve("middle", "high") == "gemini-helium-high"
        assert am.resolve("small") == "gemini-helium-medium"
        assert am.resolve("small", "low") == "gemini-helium-low"
        assert am.resolve("small", "xhigh") == "gemini-helium-xhigh"
        assert len(calls) == 1  # subsequent calls used the 24h cache

    # Verify cache shape
    saved = json.loads(cache_path.read_text(encoding="utf-8"))
    assert isinstance(saved["at"], int) and isinstance(saved["models"], list)
    assert {"id": "gemini-4-neon-high", "label": "Gemini Neon (High)"} in saved["models"]
    assert all("\t" not in m["id"] for m in saved["models"])

    # 2. Orchestrator keeps planner label's effort (medium) for big when effort=None
    set_settings(tmp, {
        "model": "Orchestrator (Neon)",
        "orchestrator": {
            "planner": "Gemini 4 Neon (Medium)",
            "executor": "Gemini Helium (High)",
        },
    })
    assert am.resolve("big") == "gemini-4-neon-medium"
    assert am.resolve("middle") == "gemini-helium-medium"
    assert am.resolve("small") == "gemini-helium-medium"
    assert am.resolve("small", "low") == "gemini-helium-low"

    # 3. Non-orchestrator selection: every tier uses `model`; big keeps label effort (else medium)
    set_settings(tmp, {"model": "Gemini Helium (Medium)"})
    assert am.resolve("big") == "gemini-helium-medium"
    assert am.resolve("big", "high") == "gemini-helium-high"
    assert am.resolve("middle") == "gemini-helium-medium"
    assert am.resolve("small") == "gemini-helium-medium"
    assert am.resolve("small", "low") == "gemini-helium-low"
    assert am.resolve("big", "xhigh") == "gemini-helium-xhigh"
    set_settings(tmp, {"model": "Gemini Helium"})
    assert am.resolve("big") == "gemini-helium-medium"

    # 4. Requested effort unavailable -> nearest lower effort, else first listed
    set_settings(tmp, {"model": "Gemini 4 Neon (High)"})
    assert am.resolve("big", "xhigh") == "gemini-4-neon-high"  # nearest lower
    assert am.resolve("small", "low") == "gemini-4-neon-medium"  # no lower -> first listed

    # 5. Multiple listed families: exact version preferred; distinct versions stay separate
    set_cache(tmp, [
        {"id": "fam-3-med", "label": "Alpha 3 Beta (Medium)"},
        {"id": "fam-3-high", "label": "Alpha 3 Beta (High)"},
        {"id": "fam-4-med", "label": "Alpha 4 Beta (Medium)"},
        {"id": "fam-4-high", "label": "Alpha 4 Beta (High)"},
    ])
    set_settings(tmp, {"model": "Alpha 4 Beta (Medium)"})
    assert am.resolve("big") == "fam-4-med"
    assert am.resolve("big", "high") == "fam-4-high"
    assert am.resolve("middle") == "fam-4-med"
    # the selected version (5) is newer than any listed one: never a silent downgrade
    set_settings(tmp, {"model": "Alpha 5 Beta (High)"})
    assert am.resolve_ex("big").status in ("vanished", "unavailable") and am.resolve("big") is None
    # TC-MPS-06: a newer version is listed next to the selected one: it wins at the same effort
    set_settings(tmp, {"model": "Alpha 3 Beta (High)"})
    assert am.resolve("big") == "fam-4-high" and am.resolve("big", "medium") == "fam-4-med"
    # a family that is not listed at all is "vanished", not "unavailable"
    set_settings(tmp, {"model": "Omega 1 Gamma (High)"})
    same = "\n".join(f"{m['id']}\t{m['label']}" for m in json.loads(Path(os.environ["AGY_MODELS_CACHE"]).read_text())["models"])
    with patch.object(am.subprocess, "run", lambda cmd, **kw: subprocess.CompletedProcess(cmd, 0, stdout=same, stderr="")):
        assert am.resolve_ex("big").status == "vanished"  # decided on a freshly listed set
    assert am.resolve_ex("big").status == "unavailable"  # the refresh failed (no CLI): never "vanished"

    # 5b. Shared contract fixture (kept in sync with agent-bridge/tests/fixtures/agy-model-cases.json)
    cases_path = Path(__file__).with_name("agy-model-cases.json")
    for case in json.loads(cases_path.read_text(encoding="utf-8"))["cases"]:
        set_cache(tmp, case["models"])
        set_settings(tmp, case["settings"])
        got, _ = call_with_stderr(am.resolve, case["tier"], case["effort"])
        assert got == case["expected"], f"{case['name']}: expected {case['expected']!r}, got {got!r}"

    # 6. Stale cache (>24h) refreshes via agy models
    calls.clear()
    set_cache(tmp, [{"id": "old-id", "label": "Gemini Helium (High)"}], age=am.CACHE_TTL_SECONDS + 10)
    set_settings(tmp, {"model": "Gemini Helium (High)"})
    with patch.object(am.subprocess, "run", fake_run):
        assert am.resolve("big") == "gemini-helium-high"
        assert len(calls) == 1

    # 7. Missing family -> None + single warning line to stderr
    set_settings(tmp, {"model": "Unknown Family (High)"})
    res, err = call_with_stderr(am.resolve, "big")
    assert res is None and len(err.strip().splitlines()) == 1

    # 8. Missing settings -> None + single warning line
    os.environ["AGY_SETTINGS_PATH"] = str(tmp / "does-not-exist.json")
    res, err = call_with_stderr(am.resolve, "big")
    assert res is None and len(err.strip().splitlines()) == 1

    # 9. CLI failing -> None + single warning line, never writes cache
    set_settings(tmp, {"model": "Gemini Helium (High)"})
    bad_cache = set_cache(tmp)
    with patch.object(am.subprocess, "run", lambda cmd, **kw: subprocess.CompletedProcess(cmd, 1, stdout="", stderr="boom")):
        res, err = call_with_stderr(am.resolve, "big")
    assert res is None and len(err.strip().splitlines()) == 1 and not bad_cache.exists()

    # 10. Unwritable cache path never raises and still returns resolved id
    set_settings(tmp, {"model": "Gemini Helium (High)"})
    blocker = tmp / "file-not-dir"
    blocker.write_text("x", encoding="utf-8")
    os.environ["AGY_MODELS_CACHE"] = str(blocker / "agy-models.json")
    with patch.object(am.subprocess, "run", fake_run):
        assert am.resolve("big") == "gemini-helium-high"

    # 11. CLI subprocess mode: prints id or empty stdout, exit 0
    cache_path = set_cache(tmp, [{"id": "gemini-helium-low", "label": "Gemini Helium (Low)"}])
    set_settings(tmp, {"model": "Gemini Helium (High)"})
    script_path = Path(__file__).with_name("agy_model.py")
    p_ok = subprocess.run([sys.executable, str(script_path), "small", "low"], capture_output=True, text=True)
    assert p_ok.returncode == 0 and p_ok.stdout == "gemini-helium-low\n", (p_ok.returncode, p_ok.stdout, p_ok.stderr)

    os.environ["AGY_SETTINGS_PATH"] = str(tmp / "missing.json")
    p_miss = subprocess.run([sys.executable, str(script_path), "small"], capture_output=True, text=True)
    assert p_miss.returncode == 0 and p_miss.stdout == "" and len(p_miss.stderr.strip().splitlines()) == 1

print("ok - agy_model")
