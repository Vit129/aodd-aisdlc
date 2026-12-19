#!/usr/bin/env python3
"""Tests for scripts/model_policy.py and the family-change flow in scripts/agy_model.py.
Temp homes, a stub `agy` and invented family names only: no network, no real CLI, no real settings."""
import importlib.util
import json
import os
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
T = Path(tempfile.mkdtemp()).resolve()
for k in [k for k in os.environ if k.startswith(("AODD_", "AGY_"))]:
    os.environ.pop(k)
os.environ.update(AODD_HOME=str(T / "aodd"), AGY_SETTINGS_PATH=str(T / "settings.json"),
                  AGY_MODELS_CACHE=str(T / "cache.json"), AGY_BIN=str(T / "agy-stub"))


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


mp, am = load("model_policy"), load("agy_model")
PY = [sys.executable, str(HERE / "model_policy.py")]


def listing(*labels):
    """models for the cache: (id, label) pairs -> [{id,label}]"""
    return [{"id": i, "label": l} for i, l in labels]


FAM_A = [("acme-zephyr-4-low", "Acme Zephyr 4 (Low)"), ("acme-zephyr-4-medium", "Acme Zephyr 4 (Medium)"),
         ("acme-zephyr-4-high", "Acme Zephyr 4 (High)")]
FAM_B = [("acme-quill-3-medium", "Acme Quill 3 (Medium)"), ("acme-quill-3-high", "Acme Quill 3 (High)")]
FAM_NEW = [("acme-mirth-1-medium", "Acme Mirth 1 (Medium)"), ("acme-mirth-1-high", "Acme Mirth 1 (High)")]


def set_cache(models):
    import time
    Path(os.environ["AGY_MODELS_CACHE"]).write_text(json.dumps({"at": int(time.time()), "models": models}))


def set_settings(data):
    p = Path(os.environ["AGY_SETTINGS_PATH"])
    p.write_text(json.dumps(data))
    return p


def run(args, **kw):
    return subprocess.run([*PY, *args], capture_output=True, text=True, env={**os.environ, **kw.get("env", {})})


def state_file(name):
    return Path(os.environ["AODD_HOME"]) / "state" / name


CALLS = T / "agy-calls"


def stub_agy(*pairs, fail=False):
    """A stub `agy models` listing `pairs` (id, label), or failing; every call is counted in CALLS."""
    listing_file = T / "agy-listing.txt"
    listing_file.write_text("".join(f"{i}\t{l}\n" for i, l in pairs))
    stub = Path(os.environ["AGY_BIN"])
    stub.write_text(f'#!/bin/sh\necho x >> "{CALLS}"\n' + ("exit 1\n" if fail else f'cat "{listing_file}"\n'))
    stub.chmod(0o755)
    CALLS.unlink(missing_ok=True)


def calls():
    return len(CALLS.read_text().split()) if CALLS.exists() else 0


def fresh_state():
    shutil.rmtree(state_file("x").parent, ignore_errors=True)
    Path(os.environ["AGY_MODELS_CACHE"]).unlink(missing_ok=True)



# ---- TC-MPS-01: all six kinds of work for Claude, agy, Codex match the old tables
WORK = {"plan": ("big", "medium"), "review": ("big", "medium"), "code": ("middle", "medium"),
        "code-complex": ("middle", "high"), "read": ("small", "medium"), "command": ("small", "low")}
CLAUDE = {"big": "opus", "middle": "sonnet", "small": "haiku"}
CODEX = {"big": "sol", "middle": "terra", "small": "luna"}
set_cache(listing(*FAM_A, *FAM_B))
set_settings({"model": "Acme Zephyr 4 (High)"})
for work, (tier, effort) in WORK.items():
    r = mp.resolve("claude", work=work)
    assert (r["tier"], r["model"], r["effort"]) == (tier, CLAUDE[tier], effort), (work, r)
    r = mp.resolve("codex", work=work)
    assert (r["tier"], r["model"], r["effort"]) == (tier, CODEX[tier], effort), (work, r)
    r = mp.resolve("agy", work=work)
    # agy: big without an explicit effort uses the effort selected in the app (High), else the work's effort
    want = "high" if tier == "big" else effort
    assert r["tier"] == tier and r["effort"] == want and r["model"] == f"acme-zephyr-4-{want}", (work, r)
set_settings({"model": "Acme Zephyr 4"})  # no effort in the app label: medium (the work's effort)
assert mp.resolve("agy", work="plan")["model"] == "acme-zephyr-4-medium"
assert mp.resolve("claude", tier="small")["effort"] == "medium"  # tier default = first work listed for the tier

# ---- TC-MPS-03: explicit values win, each independently; a full model id is never changed
r = mp.resolve("claude", work="read", effort="high")
assert (r["model"], r["effort"], r["source"]["effort"], r["source"]["model"]) == ("haiku", "high", "explicit", "policy")
r = mp.resolve("claude", work="read", model="claude-old-id")
assert (r["model"], r["effort"], r["source"]["model"]) == ("claude-old-id", "medium", "explicit")
r = mp.resolve("agy", work="code", model="acme-zephyr-3-low")
assert r["model"] == "acme-zephyr-3-low" and r["effort"] == "medium"

# ---- TC-MPS-02/05: one edit in the policy file changes the answer; broken policy is a clear error
pol = T / "models.json"
data = json.loads((ROOT / "rules/effort/models.json").read_text())
data["work"]["read"]["effort"] = "xhigh"
pol.write_text(json.dumps(data))
p = run(["resolve", "--tool", "claude", "--work", "read", "--json"], env={"AODD_MODELS_FILE": str(pol)})
assert p.returncode == 0 and json.loads(p.stdout)["effort"] == "xhigh", p
for bad, why in (("", "missing"), ("{not json", "corrupt"), (json.dumps({**data, "schema": 2}), "schema")):
    if bad:
        pol.write_text(bad)
    else:
        pol.unlink()
    p = run(["resolve", "--tool", "claude", "--work", "read"], env={"AODD_MODELS_FILE": str(pol)})
    assert p.returncode == 1 and len(p.stderr.strip().splitlines()) == 1 and "model_policy" in p.stderr, (why, p)
p = run(["resolve", "--tool", "claude", "--work", "nope"])
assert p.returncode == 1 and len(p.stderr.strip().splitlines()) == 1
assert run(["resolve", "--tool", "claude"]).returncode == 2  # neither --work nor --tier
assert (ROOT / "rules/effort/models.json").is_file()
default = json.loads(run(["resolve", "--tool", "claude", "--work", "read", "--json"]).stdout)  # relative lookup
assert default["effort"] == "medium" and default["model"] == "haiku"

# ---- TC-MPS-06..09 live in test_agy_model.py; here: the choose / choices / pending flow
# TC-MPS-17: first run records the list silently
set_cache(listing(*FAM_A, *FAM_B))
set_settings({"model": "Orchestrator (Acme)", "orchestrator": {"planner": "Acme Zephyr 4 (High)", "executor": "Acme Quill 3 (Medium)"}})
import shutil
shutil.rmtree(state_file("x").parent, ignore_errors=True)
for f in (state_file("agy-families.json"), state_file("agy-pending-choice.json")):
    assert not f.exists()
assert am.resolve_ex("big").model_id == "acme-zephyr-4-high"
assert state_file("agy-families.json").is_file() and not state_file("agy-pending-choice.json").exists()

# TC-MPS-11: a new family: keep using the current model, write a ready-to-show message
set_cache(listing(*FAM_A, *FAM_B, *FAM_NEW, ("acme-orchestrator", "Orchestrator (Acme)"), ("other-vendor-1", "Zeta Gust (High)")))
r = am.resolve_ex("middle")
assert r.status == "ok" and r.model_id == "acme-quill-3-medium", r
pend = json.loads(state_file("agy-pending-choice.json").read_text())
msg = pend["message"]
assert "Acme Mirth" in msg and "choose" in msg and "--keep" in msg and "Acme Zephyr" in msg, msg
assert "Orchestrator (Acme)" not in msg and "New family: Acme Mirth." in msg, msg  # another vendor is listed as available, never as new
# vendor filter: a family of another vendor, or an Orchestrator entry, is not "new"
assert pend["new"] == ["Acme Mirth"], pend

# choices shows current, available, new and the command
p = run(["choices", "--json"])
ch = json.loads(p.stdout)
assert p.returncode == 0 and ch["new"] == ["Acme Mirth"] and "Acme Zephyr" in ch["available"] and ch["mode"] == "orchestrator", p
assert "choose" in ch["command"]
assert "Acme Mirth" in run(["choices"]).stdout

# TC-MPS-12: keep -> no more questions about these families; a further new family asks again
p = run(["choose", "--keep"])
assert p.returncode == 0, p
assert not state_file("agy-pending-choice.json").exists()
am.resolve_ex("big")
assert not state_file("agy-pending-choice.json").exists()
set_cache(listing(*FAM_A, *FAM_B, *FAM_NEW, ("acme-vale-2-high", "Acme Vale 2 (High)")))
am.resolve_ex("big")
assert json.loads(state_file("agy-pending-choice.json").read_text())["new"] == ["Acme Vale"]
run(["choose", "--keep"])

# TC-MPS-13: choose writes only the needed keys, keeps the rest, the mode and leaves a backup
sp = set_settings({"model": "Orchestrator (Acme)", "theme": "dark", "orchestrator": {"planner": "Acme Zephyr 4 (High)", "executor": "Acme Quill 3 (Medium)", "extra": 1}, "nested": {"k": [1, 2]}})
os.chmod(sp, 0o600)
before = json.loads(sp.read_text())
p = run(["choose", "--planner", "Acme Mirth", "--executor", "acme vale"])
assert p.returncode == 0, p
after = json.loads(sp.read_text())
assert after["orchestrator"]["planner"] == "Acme Mirth 1 (High)", after  # old label carried High
assert after["orchestrator"]["executor"] == "Acme Vale 2 (High)", after  # old label carried Medium; the family lists only High
assert {k: v for k, v in after.items() if k != "orchestrator"} == {k: v for k, v in before.items() if k != "orchestrator"}
assert after["orchestrator"]["extra"] == 1
assert stat.S_IMODE(sp.stat().st_mode) == 0o600
bak = [f for f in sp.parent.iterdir() if f.name.startswith(sp.name) and f.name != sp.name]
assert bak and json.loads(bak[0].read_text()) == before
assert not state_file("agy-pending-choice.json").exists()
assert run(["choose", "--planner", "Nonexistent Family"]).returncode == 1  # validated against the list
assert json.loads(sp.read_text()) == after
assert run(["choose", "--model", "Acme Mirth"]).returncode == 1  # Orchestrator selected: use planner/executor
assert run(["choose", "--keep", "--planner", "Acme Mirth"]).returncode == 1
# single-model selection: --model
sp = set_settings({"model": "Acme Quill 3 (High)", "other": True})
assert run(["choose", "--planner", "Acme Mirth"]).returncode == 1
assert run(["choose", "--model", "Acme Zephyr", "--effort", "low"]).returncode == 0
assert json.loads(sp.read_text()) == {"model": "Acme Zephyr 4 (Low)", "other": True}

# TC-MPS-14: the selected family vanished: no Orchestrator fallback, options shown, distinct exit code
set_settings({"model": "Acme Quill 3 (High)"})
run(["choose", "--keep"])
set_cache(listing(*FAM_A, *FAM_NEW))
stub_agy(*FAM_A, *FAM_NEW)  # the one refresh before "gone" is declared sees the same list
r = am.resolve_ex("big")
assert r.status == "vanished" and r.model_id is None and "Acme Quill" in r.message
pend = json.loads(state_file("agy-pending-choice.json").read_text())
assert pend["vanished"] == ["Acme Quill"] and "Acme Zephyr" in pend["message"]
p = run(["resolve", "--tool", "agy", "--work", "code"])
assert p.returncode == mp.EXIT_VANISHED == 3, p
assert "Acme Quill" in p.stderr and "choose" in p.stderr
pj = run(["resolve", "--tool", "agy", "--work", "code", "--json"])
assert pj.returncode == 3 and json.loads(pj.stdout)["model"] is None
assert run(["resolve", "--tool", "claude", "--work", "code"]).returncode == 0  # other tools unaffected
# an answer clears it
assert run(["choose", "--model", "Acme Zephyr"]).returncode == 0
assert not state_file("agy-pending-choice.json").exists()
assert run(["resolve", "--tool", "agy", "--work", "code"]).returncode == 0

# TC-MPS-16: a failed or empty `agy models` is never "vanished", never asks, never writes state or cache
set_settings({"model": "Acme Zephyr 4 (High)"})
fam_before = state_file("agy-families.json").read_text()
Path(os.environ["AGY_MODELS_CACHE"]).unlink()
for body in ("exit 1", "echo 'header only'", "true"):
    stub = Path(os.environ["AGY_BIN"])
    stub.write_text(f"#!/bin/sh\n{body}\n")
    stub.chmod(0o755)
    r = am.resolve_ex("big")
    assert r.status == "unavailable" and r.model_id is None, (body, r)
    assert not Path(os.environ["AGY_MODELS_CACHE"]).exists()
    assert state_file("agy-families.json").read_text() == fam_before
    assert not state_file("agy-pending-choice.json").exists()
    p = run(["resolve", "--tool", "agy", "--work", "code", "--json"])
    assert p.returncode == 0 and json.loads(p.stdout)["model"] is None, p
# empty cached list too
Path(os.environ["AGY_MODELS_CACHE"]).write_text(json.dumps({"at": 9999999999, "models": []}))
assert am.resolve_ex("big").status == "unavailable"
Path(os.environ["AGY_MODELS_CACHE"]).unlink()

# the library API keeps its fail-soft contract
set_cache(listing(*FAM_A))
assert am.resolve("big") == "acme-zephyr-4-high"
set_settings({"model": "Acme Gone 1 (High)"})
assert am.resolve("big") is None
# ---- review fixes 2-4: stub `agy` that counts its calls; invented names only
FERN = [("acme-fern-1-high", "Acme Fern 1 (High)")]
MOSS = [("acme-moss-1-medium", "Acme Moss 1 (Medium)"), ("acme-moss-1-high", "Acme Moss 1 (High)")]

# 2a: the cache is younger than 24h but stale (no Moss); the app already selects Moss: refresh once, then resolve
fresh_state()
set_cache(listing(*FERN))
stub_agy(*FERN, *MOSS)
set_settings({"model": "Acme Moss 1 (High)"})
r = am.resolve_ex("big")
assert r.status == "ok" and r.model_id == "acme-moss-1-high" and calls() == 1, (r, calls())
assert not state_file("agy-pending-choice.json").exists()
assert "acme-moss-1-high" in Path(os.environ["AGY_MODELS_CACHE"]).read_text()  # the fresh list replaced the cache
am.resolve_ex("big")
assert calls() == 1  # now cached: no second call

# 2b: the refresh fails or is empty: "unavailable", and nothing is written
for fail, pairs in ((True, FERN), (False, ())):
    fresh_state()
    set_cache(listing(*FERN))
    stub_agy(*FERN)
    set_settings({"model": "Acme Fern 1 (High)"})
    am.resolve_ex("big")  # seeds the remembered families
    seeded = state_file("agy-families.json").read_text()
    cache_before = Path(os.environ["AGY_MODELS_CACHE"]).read_bytes()
    set_settings({"model": "Acme Moss 1 (High)"})
    stub_agy(*pairs, fail=fail)
    r = am.resolve_ex("big")
    assert r.status == "unavailable" and r.model_id is None, (fail, r)
    assert state_file("agy-families.json").read_text() == seeded and not state_file("agy-pending-choice.json").exists()
    assert Path(os.environ["AGY_MODELS_CACHE"]).read_bytes() == cache_before
    p = run(["resolve", "--tool", "agy", "--work", "code", "--json"])
    assert p.returncode == 0 and json.loads(p.stdout)["model"] is None, p

# 2c: a list that was just fetched is not fetched again
fresh_state()
stub_agy(*FERN)
set_settings({"model": "Acme Moss 1 (High)"})
r = am.resolve_ex("big")
assert r.status == "vanished" and calls() == 1, (r, calls())

# 2d: choices and choose follow the same rule: a family only in the fresh list can be chosen; a failed refresh changes nothing
fresh_state()
set_cache(listing(*FERN))
stub_agy(*FERN, *MOSS)
sp = set_settings({"model": "Acme Fern 1 (High)", "keep": 1})
assert run(["choose", "--model", "Acme Moss"]).returncode == 0 and json.loads(sp.read_text()) == {"model": "Acme Moss 1 (High)", "keep": 1}
fresh_state()
set_cache(listing(*FERN))
sp = set_settings({"model": "Acme Fern 1 (High)"})
stub_agy(*FERN, fail=True)
assert run(["choose", "--model", "Acme Moss"]).returncode == 1 and json.loads(sp.read_text()) == {"model": "Acme Fern 1 (High)"}
fresh_state()
set_cache(listing(*FERN))
sp = set_settings({"model": "Acme Moss 1 (High)"})  # selected family only in the fresh list
stub_agy(*FERN, *MOSS)
ch = json.loads(run(["choices", "--json"]).stdout)
assert ch["vanished"] == [] and "Acme Moss" in ch["available"], ch

# 3: every vendor is remembered; a vendor switch does not make that vendor's old families "new"
OTHER = [("other-one-1-high", "Other One 1 (High)"), ("other-two-1-high", "Other Two 1 (High)")]
fresh_state()
stub_agy(*FERN, *OTHER)
set_settings({"model": "Acme Fern 1 (High)"})
assert am.resolve_ex("big").status == "ok" and not state_file("agy-pending-choice.json").exists()
set_settings({"model": "Other One 1 (High)"})
assert am.resolve_ex("big").status == "ok" and not state_file("agy-pending-choice.json").exists()
# a new family of another vendor is recorded as known silently (simpler than asking later); a new one of the selected vendor asks
stub_agy(*FERN, *OTHER, ("acme-gale-1-high", "Acme Gale 1 (High)"), ("other-three-1-high", "Other Three 1 (High)"))
Path(os.environ["AGY_MODELS_CACHE"]).unlink()
am.resolve_ex("big")
assert json.loads(state_file("agy-pending-choice.json").read_text())["new"] == ["Other Three"]
set_settings({"model": "Acme Fern 1 (High)"})
am.resolve_ex("big")
assert not state_file("agy-pending-choice.json").exists()  # Acme Gale was recorded as known, not lost into a question

# 4: a new family the user already selected in the app counts as answered; the others stay pending
fresh_state()
stub_agy(*FERN, ("acme-quill-3-medium", "Acme Quill 3 (Medium)"))
set_settings({"model": "Orchestrator (Acme)", "orchestrator": {"planner": "Acme Fern 1 (High)", "executor": "Acme Quill 3 (Medium)"}})
am.resolve_ex("big")
stub_agy(*FERN, ("acme-quill-3-medium", "Acme Quill 3 (Medium)"), *MOSS, ("acme-gale-1-high", "Acme Gale 1 (High)"))
Path(os.environ["AGY_MODELS_CACHE"]).unlink()
am.resolve_ex("big")
assert json.loads(state_file("agy-pending-choice.json").read_text())["new"] == ["Acme Moss", "Acme Gale"]
set_settings({"model": "Orchestrator (Acme)", "orchestrator": {"planner": "Acme Fern 1 (High)", "executor": "Acme Moss 1 (Medium)"}})
am.resolve_ex("big")
assert json.loads(state_file("agy-pending-choice.json").read_text())["new"] == ["Acme Gale"]
set_settings({"model": "Orchestrator (Acme)", "orchestrator": {"planner": "Acme Fern 1 (High)", "executor": "Acme Gale 1 (High)"}})
am.resolve_ex("big")
assert not state_file("agy-pending-choice.json").exists()
# 6: the selected version is newer than any listed one: refresh once; never a silent downgrade
Q4 = [("acme-quill-4-medium", "Acme Quill 4 (Medium)"), ("acme-quill-4-high", "Acme Quill 4 (High)")]
Q5 = [("acme-quill-5-high", "Acme Quill 5 (High)")]
fresh_state()
set_cache(listing(*Q4))  # stale: the user selected 5 in the app after this was cached
stub_agy(*Q4, *Q5)
set_settings({"model": "Acme Quill 5 (High)"})
r = am.resolve_ex("big")
assert r.status == "ok" and r.model_id == "acme-quill-5-high" and calls() == 1, (r, calls())
# refresh fails or is empty: unavailable, state untouched
for fail, pairs in ((True, Q4), (False, ())):
    fresh_state()
    set_cache(listing(*Q4))
    stub_agy(*Q4)
    set_settings({"model": "Acme Quill 4 (High)"})
    am.resolve_ex("big")
    seeded, cache_before = state_file("agy-families.json").read_text(), Path(os.environ["AGY_MODELS_CACHE"]).read_bytes()
    set_settings({"model": "Acme Quill 5 (High)"})
    stub_agy(*pairs, fail=fail)
    r = am.resolve_ex("big")
    assert r.status == "unavailable" and r.model_id is None, (fail, r)
    assert state_file("agy-families.json").read_text() == seeded and not state_file("agy-pending-choice.json").exists()
    assert Path(os.environ["AGY_MODELS_CACHE"]).read_bytes() == cache_before
# still lower after the refresh: vanished with an accurate message, exit 3, keep refused, choose accepts the older version
fresh_state()
set_cache(listing(*Q4))
stub_agy(*Q4)
sp = set_settings({"model": "Acme Quill 5 (High)", "other": 1})
r = am.resolve_ex("big")
assert r.status == "vanished" and r.model_id is None and calls() == 1, (r, calls())
assert "Acme Quill 5" in r.message and "4" in r.message and "no longer listed" in r.message, r.message
assert json.loads(state_file("agy-pending-choice.json").read_text())["vanished"]
p = run(["resolve", "--tool", "agy", "--work", "code"])
assert p.returncode == 3 and "Acme Quill 5" in p.stderr, p
assert run(["choose", "--keep"]).returncode == 1 and json.loads(sp.read_text())["model"] == "Acme Quill 5 (High)"
assert run(["choose", "--model", "Acme Quill"]).returncode == 0 and json.loads(sp.read_text()) == {"model": "Acme Quill 4 (High)", "other": 1}
assert not state_file("agy-pending-choice.json").exists()
assert run(["resolve", "--tool", "agy", "--work", "code"]).returncode == 0
# same or higher listed version, or no version in the selected label: unchanged (4 -> 5 stays automatic)
for label, want in (("Acme Quill 4 (High)", "acme-quill-5-high"), ("Acme Quill (High)", "acme-quill-5-high"), ("Acme Quill 5 (High)", "acme-quill-5-high")):
    fresh_state()
    set_cache(listing(*Q4, *Q5))
    stub_agy(*Q4, *Q5)
    set_settings({"model": label})
    r = am.resolve_ex("big")
    assert r.status == "ok" and r.model_id == want and calls() == 0, (label, r)
print("ok - model_policy")
