#!/usr/bin/env python3
"""Self-test for skill_learning_report (curator): python3 scripts/test_skill_learning_report.py"""
import importlib.util
import json
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("rep", Path(__file__).with_name("skill_learning_report.py"))
rep = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rep)

# curator: states, lint, overlap, archive (never delete)
from datetime import date
root = Path(tempfile.mkdtemp())
def mk(name, head, body="x"):
    (root / name).mkdir(parents=True, exist_ok=True)
    (root / name / "SKILL.md").write_text(f"---\n{head}\n---\n{body}")
mk("old-auto", "name: a\ndescription: alpha beta gamma delta\nversion: 0.1.0\norigin: auto-captured\ncreated: 2026-08-01")
mk("young-auto", "name: b\ndescription: unrelated words here only\nversion: 0.1.0\norigin: auto-captured\ncreated: 2026-10-01")
mk("old-human", "name: c\ndescription: alpha beta gamma delta\ncreated: 2026-08-01", body="see references/gone.md")
mk("pinned-auto", "name: d\ndescription: zzzz\nversion: 1.0.0\norigin: auto-captured\npinned: true\ncreated: 2026-01-01")
rep.skill_files = lambda: sorted(root.glob("*/SKILL.md"))
rows, overlap = rep.curate([(date(2026, 10, 14), "used-elsewhere")], today=date(2026, 10, 15))
st = {r["skill"]: r for r in rows}
assert st["old-auto"]["state"] == "archive" and st["young-auto"]["state"] == "new"
assert "auto-captured, no use for" in st["old-auto"]["why"] and "flagged only" in st["old-human"]["why"]   # every candidate carries its reason
assert st["old-human"]["state"] == "stale" and st["pinned-auto"]["state"] == "pinned"     # only auto-captured get archived
assert "no version in frontmatter" in st["old-human"]["lint"] and any("dead refs" in l for l in st["old-human"]["lint"])
assert ("old-auto", "old-human") in overlap
mk("reborn-auto", "name: e\ndescription: qqqq\nversion: 0.1.0\norigin: auto-captured\ncreated: 2026-10-10")
r2, _ = rep.curate([(date(2026, 8, 1), "reborn-auto")], today=date(2026, 10, 15))   # old use of a same-named skill
assert {r["skill"]: r for r in r2}["reborn-auto"]["state"] == "new"
(root / "reborn-auto/SKILL.md").unlink(); (root / "reborn-auto").rmdir()
moved = rep.archive(rows)
assert moved == [str(root / ".archive" / "old-auto")] and (root / ".archive/old-auto/SKILL.md").is_file() and not (root / "old-auto").exists()
led = root / "led.json"
assert (date(2026, 9, 1), "x") in rep.with_ledger([(date(2026, 9, 1), "x")], led)
assert (date(2026, 9, 1), "x") in rep.with_ledger([], led)                          # survives transcript cleanup
m = [next(g for g in mm.groups() if g) for mm in rep.CALL.finditer('"file_path": "/srv/u/.claude/skills/foo/SKILL.md" <command-name>/bar:baz</command-name>')]
assert m == ["foo", "bar:baz"]

# Antigravity transcript parsing + rework_by_skill before/after last_improved
import os
agy_root = root / "agy-brain"
s1 = agy_root / "sess-1" / ".system_generated" / "logs"
s2 = agy_root / "sess-2" / ".system_generated" / "logs"
s3 = agy_root / "sess-3" / ".system_generated" / "logs"
for s in (s1, s2, s3):
    s.mkdir(parents=True)
(s1 / "transcript.jsonl").write_text('{"content":"read skills/debug/SKILL.md"}\n')
(s2 / "transcript.jsonl").write_text(json.dumps({"tool_calls": [{"name": "Skill", "args": {"skill": "debug"}}]}) + "\n")
(s3 / "transcript.jsonl").write_text('{"content":"read skills/debug/SKILL.md"}\n')

wl_dir = root / "work-log"
wl_dir.mkdir()
(wl_dir / "2026-12.jsonl").write_text("\n".join([
    json.dumps({"session": "sess-1", "signals": ["correction"], "ts": "2026-12-05T10:00:00"}),
    json.dumps({"session": "sess-2", "signals": [], "ts": "2026-12-12T10:00:00"}),
    json.dumps({"session": "sess-3", "signals": [], "ts": "2026-12-15T10:00:00"}),
]) + "\n")

prev_agy = os.environ.get("AODD_AGY_TRANSCRIPTS")
prev_home = rep.HOME
try:
    os.environ["AODD_AGY_TRANSCRIPTS"] = str(agy_root)
    rep.HOME = root / "empty-claude"
    calls, sid_map = rep.session_skill_map()
    assert ("debug" in {s for _, s in calls}) and set(sid_map) == {"sess-1", "sess-2", "sess-3"}, (calls, sid_map)
    wl_s = rep.work_log_sessions(wl_dir)
    sr, ba = rep.rework_by_skill(sid_map, wl_s, [("debug", "2026-12-10")])
    assert sr == [{"skill": "debug", "sessions_used": 3, "sessions_with_rework": 1, "rework_rate": 0.3333}], sr
    assert len(ba) == 1 and ba[0]["before"]["rate"] == 1.0 and ba[0]["after"]["rate"] == 0.0 and ba[0]["delta"] == -1.0, ba
finally:
    rep.HOME = prev_home
    if prev_agy is None:
        os.environ.pop("AODD_AGY_TRANSCRIPTS", None)
    else:
        os.environ["AODD_AGY_TRANSCRIPTS"] = prev_agy

print("ok - skill_learning_report self-test passed")
