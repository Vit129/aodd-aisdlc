import os as _os
for _k in [k for k in _os.environ if k.startswith("AODD_")]:  # a live install sets these; tests own their env
    del _os.environ[_k]
import json,importlib.util,tempfile,pathlib,os
spec=importlib.util.spec_from_file_location("w",os.path.join(os.path.dirname(os.path.abspath(__file__)),"work-log.py"));w=importlib.util.module_from_spec(spec);spec.loader.exec_module(w)
d=pathlib.Path(tempfile.mkdtemp());w.LOG_DIR=d
t=d/"t.jsonl"
t.write_text("\n".join([
    json.dumps({"type":"assistant","message":{"usage":{"input_tokens":100,"output_tokens":50},"content":[{"type":"tool_use","name":"Bash","input":{}}]}}),
    json.dumps({"type":"user","message":{"content":"ไม่ใช่ ทำใหม่"}}),
]))
e=w.entry({"session_id":"s1","transcript_path":str(t),"cwd":"/x/proj"})
assert e["tokens"]==150 and e["tool_calls"]==1 and e["owner"]=="proj" and e["signals"],e
assert w.entry({"session_id":"","transcript_path":str(t)}) is None
(d/"2026-10.jsonl").write_text(json.dumps({**e,"tokens":10})+"\n"+json.dumps(e)+"\n")
r=w.report("2026-10"); assert "| proj | 1 | 150 | 1 |" in r,r   # last line per session wins
print("ok")

# AODD_WORKLOG_SKIP globs (empty by default) keep matching sessions out of the log
import os as _os
home = _os.path.expanduser("~")
assert w.project_of(home + "/work/private/x") == "x"
_os.environ["AODD_WORKLOG_SKIP"] = _os.pathsep.join([home + "/work/private/*", home + "/.scratch*"])
assert w.project_of(home + "/work/private/x") is None and w.project_of(home + "/.scratch/y") is None
assert w.project_of(home + "/work/public/x") == "x"

# unreachable $AODD_WORKLOG parent -> entry goes to $AODD_STATE/work-log with a note; default dir is untouched
w.FALLBACK_DIR = d / "state/work-log"; w.LOG_DIR = d / "missing/central/work-log"
e2 = {"ts": "2026-10-02T00:00:00", "session": "s2"}
assert w.log_dir(e2) == w.LOG_DIR and "note" not in e2         # env unset: default behaviour
_os.environ["AODD_WORKLOG"] = str(w.LOG_DIR)
assert w.log_dir(e2) == w.FALLBACK_DIR and "missing" in e2["note"]
w.LOG_DIR = d / "wl2"; assert w.log_dir({}) == w.LOG_DIR     # parent exists: no fallback
_os.environ.pop("AODD_WORKLOG")

# a session spanning two months counts only the tokens added within each month (snapshots are cumulative)
w.FALLBACK_DIR = d / "fb-none"; w.LOG_DIR = d / "span"; w.LOG_DIR.mkdir()
def snap(sid, ts, tok): return json.dumps({"ts": ts, "session": sid, "owner": "p", "tokens": tok, "tool_calls": 1, "signals": []}) + "\n"
(w.LOG_DIR / "2026-11.jsonl").write_text(snap("a", "2026-11-30T10:00:00", 60) + snap("a", "2026-11-30T23:00:00", 100))
(w.LOG_DIR / "2026-12.jsonl").write_text(snap("a", "2026-12-01T01:00:00", 250) + snap("b", "2026-12-01T02:00:00", 40))
assert "| p | 1 | 100 | 0 |" in w.report("2026-11"), w.report("2026-11")
assert "| p | 2 | 190 | 0 |" in w.report("2026-12"), w.report("2026-12")   # a: 250-100, b: 40 (not in Nov), both still counted as sessions
(w.LOG_DIR / "2027-01.jsonl").write_text(snap("c", "2027-01-01T00:00:00", 5))
assert "| p | 1 | 5 | 0 |" in w.report("2027-01")                              # previous month (2026-12) has no "c"
(w.LOG_DIR / "2026-12.jsonl").write_text(snap("a", "2026-12-01T01:00:00", 90))
assert "| p | 1 | 0 | 0 |" in w.report("2026-12")                              # clamp at 0, never negative
(w.LOG_DIR / "2026-11.jsonl").unlink()
(w.LOG_DIR / "2026-12.jsonl").write_text(snap("a", "2026-12-01T01:00:00", 250))
assert "| p | 1 | 250 | 0 |" in w.report("2026-12")                            # previous month file missing: unchanged
(w.LOG_DIR / "2026-12.jsonl").write_text(snap("a", "2026-12-31T23:00:00", 300))
(w.LOG_DIR / "2027-01.jsonl").write_text(snap("a", "2027-01-01T00:00:00", 320))
assert "| p | 1 | 20 | 0 |" in w.report("2027-01"), w.report("2027-01")      # year rollover Dec -> Jan
print("ok span")
