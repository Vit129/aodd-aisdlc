import os as _os
for _k in [k for k in _os.environ if k.startswith("AODD_")]:  # a live install sets these; tests own their env
    del _os.environ[_k]
import json, importlib.util, os, pathlib, tempfile
spec = importlib.util.spec_from_file_location("g", os.path.join(os.path.dirname(os.path.abspath(__file__)), "agent_ops_gather.py"))
g = importlib.util.module_from_spec(spec); spec.loader.exec_module(g)
d = pathlib.Path(tempfile.mkdtemp())
(d / "1.jsonl").write_text("read skills/mapper/SKILL.md")
(d / "2.jsonl").write_text("more mapper talk")
(d / "claude.jsonl").write_text('skills list: mapper, agent-ops ... {"skill":"agent-ops"}')
n, use = g.skill_usage(["mapper", "agent-ops", "fitness"], [d / "1.jsonl", d / "2.jsonl", d / "claude.jsonl"])
assert n == 3, n
assert use == {"mapper": 1, "agent-ops": 1, "fitness": 0}, use   # bare name mention is not a use
import subprocess, sys, os
out = d / "out.md"
env = {**os.environ, "CLAUDE_HOME": str(d / "c"), "CODEX_HOME": str(d / "none"), "AODD_HOME": str(d / "aodd"), "AODD_AGY_TRANSCRIPTS": str(d / "no-agy")}
(d / "c/skills/foo").mkdir(parents=True); (d / "c/skills/foo/SKILL.md").write_text("---\nname: foo\n---\n")
r = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "agent_ops_gather.py"), str(out)], env=env, capture_output=True, text=True)
assert r.returncode == 0, r.stderr
txt = out.read_text()
assert "# Agent: claude" in txt and "foo: 0" in txt and "UNUSED" in txt and "# Agent: codex" not in txt and "Skill learning loop" in txt
# Antigravity usage section: silent without transcripts, per-session counts with them
assert "antigravity" not in txt
b = d / "agy/brain/conv1"; b.mkdir(parents=True)
(b / "t.jsonl").write_text(json.dumps({"tool_calls": [{"name": "Skill", "args": {"skill": "x:mapper"}}, {"name": "run_command", "args": {}}]}) + "\n"
                           + json.dumps({"tool_calls": [{"name": "view_file", "args": {"AbsolutePath": "/h/skills/fitness/SKILL.md"}}]}) + "\n")
r = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "agent_ops_gather.py"), str(out)],
                   env={**env, "AODD_AGY_TRANSCRIPTS": str(d / "agy/brain")}, capture_output=True, text=True)
assert r.returncode == 0 and "- brain/conv1: 3 / fitness, mapper" in out.read_text(), out.read_text()
# placeholders quoted in docs are not skills, and sessions without any tool call are reported as a share
c = d / "agy/brain/conv2"; c.mkdir(parents=True)
(c / "t.jsonl").write_text("see skills/<name>/SKILL.md, skills/*/SKILL.md, skills/s/SKILL.md and skills/demo-dev/SKILL.md\n")
r = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "agent_ops_gather.py"), str(out)],
                   env={**env, "AODD_AGY_TRANSCRIPTS": str(d / "agy/brain")}, capture_output=True, text=True)
assert r.returncode == 0, r.stderr
assert "- brain/conv2: 0 / demo-dev\n" in out.read_text() + "\n", out.read_text()
assert "Sessions with no tool call: 1 of 2" in out.read_text(), out.read_text()
print("ok")
