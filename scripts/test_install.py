import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# In a linked worktree the project is the main repo, whatever the worktree folder is called.
_git = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True)
PROJECT = Path(_git.stdout.strip()).parent.name if _git.returncode == 0 else ROOT.name
T = Path(tempfile.mkdtemp())
env = {k: v for k, v in os.environ.items() if not k.startswith("AODD_")}
REA_LOG = T / "rea.log"                                                          # stub REA launcher: never npx/network
(T / "rea").write_text(f'#!/bin/sh\necho "$@" >> "{REA_LOG}"\n'); (T / "rea").chmod(0o755)
(T / "claude-cli").write_text('#!/bin/sh\nexit 0\n'); (T / "claude-cli").chmod(0o755)
env.update(GEMINI_HOME=str(T / "gemini-never-installed"), CLAUDE_HOME=str(T / "claude"), CODEX_HOME=str(T / "codex"), AGY_HOME=str(T / "agy-never-installed"), CLAUDE_BIN=str(T / "claude-cli"), AODD_SCHEDULES_DRY_RUN="1", AODD_REA_CMD=str(T / "rea"))


def run_rc(*flags, extra=None):
    p = subprocess.run(["bash", str(ROOT / "install.sh"), *flags], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                       env={**env, **(extra or {})})
    return p.returncode, p.stdout


def run(*flags, extra=None, home=None):
    p = subprocess.run(["bash", str(ROOT / "install.sh"), *flags], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                       env={**env, **(extra or {})})
    assert p.returncode == 0, p.stderr
    return p.stdout


# Selected agents receive the workflow, standalone skills, and their shared dependencies.
setup = T / "setup-all"
setup_env = {"CLAUDE_HOME": str(setup / "claude"), "CODEX_HOME": str(setup / "codex"),
             "GEMINI_HOME": str(setup / "gemini"), "AGY_HOME": str(setup / "agy")}
run("--codex", "--agy", extra=setup_env)
assert "@rules/ai-sdlc-workflow.md" in (setup / "claude/CLAUDE.md").read_text()
for agent, instruction in (("codex", "AGENTS.md"), ("gemini", "AGENTS.md")):
    assert "Triage: every request" in (setup / agent / instruction).read_text()
for agent in ("claude", "codex", "agy"):
    for ref in ("bug-hunt.md", "incident-record.md", "course-check.md"):
        assert (setup / agent / "skills/ai-sdlc/references" / ref).is_file()
    # phase1-interview.md tells every agent to run this one
    assert (setup / agent / "scripts/check_html.py").is_file(), agent
    destination = setup / agent
    for skill in ("ai-sdlc", "sdlc-review", "incident", "debug"):
        entry = Path("skills") / skill / "SKILL.md"
        assert (destination / entry).read_bytes() == (ROOT / entry).read_bytes(), (agent, entry)
    for entry in (
        "rules/coding/review-report.md",
        "skills/ai-sdlc/references/phase-skills.md",
        "skills/ai-sdlc/phases/phase2-architect-design.md",
        "skills/ai-sdlc/phases/phase3-test-plan.md",
        "skills/ai-sdlc/phases/phase4-dev-implement.md",
        "skills/ai-sdlc/references/api-contract.md",
        "skills/ai-sdlc/references/ui-check.md",
        "skills/sdlc-review/references/backend-code-review.md",
        "skills/sdlc-review/references/frontend-code-review.md",
        "skills/macos-swiftui/references/macos-code-review.md",
        "skills/delivery-workflow/references/shell-code-review.md",
        "skills/hook-authoring/references/python-code-review.md",
    ):
        assert (destination / entry).is_file(), (agent, entry)
    plans = subprocess.check_output(
        ["python3", str(destination / "hooks/_aodd_paths.py"), "plans", str(ROOT)],
        text=True, env={**env, "AODD_PLANS": str(T / "plans/{project}")},
    ).strip()
    assert Path(plans) == T / "plans" / PROJECT, (agent, plans)

assert "no drift" in run("--check", extra=setup_env)
out = run("--dry-run", "--codex")
assert "AGENTS" in out and "would register" in out and not (T / "codex").exists() and not (T / "claude").exists()

(T / "codex").mkdir()
(T / "codex/AGENTS.md").write_text("# mine\n")
(T / "claude/hooks").mkdir(parents=True)
mine = T / "claude/hooks/my-own-hook.py"; mine.write_text("x"); mine.chmod(0o644)
(T / "codex/hooks.json").write_text(json.dumps({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo mine"}]}]}}))
run("--codex")
first = (T / "codex/AGENTS.md").read_text()
run("--codex")
assert (T / "codex/AGENTS.md").read_text() == first, "second run must not change AGENTS.md"
assert first.startswith("# mine\n") and first.count("<!-- aodd:begin -->") == 1 and first.count("<!-- aodd:end -->") == 1
assert (T / "codex/AGENTS.md.aodd-bak").read_text() == "# mine\n" and (T / "codex/hooks.json.aodd-bak").is_file()
(T / "codex/AGENTS.md").write_text(first.replace("AODD", "AODD-EDITED", 1))   # a changed block is replaced, not duplicated
run("--codex")
assert (T / "codex/AGENTS.md").read_text() == first
hooks = json.loads((T / "codex/hooks.json").read_text())["hooks"]
assert set(hooks) == {"Stop", "PreToolUse", "PostToolUse"} and len(hooks["Stop"]) == 2   # theirs + aodd-hooks dispatch Stop, once
assert (T / "codex/skills/ai-sdlc/SKILL.md").is_file() and (T / "codex/agents/auditor.md").is_file()
assert (T / "codex/skills/project-blueprint/references/release-profiles.md").is_file()
assert (T / "claude/skills/project-blueprint/references/release-profiles.md").is_file()
assert (T / "codex/hooks/aodd-hooks").is_file() and (T / "claude/settings.json").is_file()   # --codex is in addition to the Claude install
assert (T / "claude/skills/ai-sdlc/phases/phase1-interview.md").is_file() and not (T / "claude/rules/ai-sdlc/phases").exists()   # phase files are on-demand: under the skill, never under rules/ (Claude Code auto-loads rules/)
assert (T / "claude/hooks/_aodd_paths.py").is_file() and (T / "codex/hooks/_aodd_paths.py").is_file()   # the shared resolver rides along
assert (mine.stat().st_mode & 0o777) == 0o644, "install must not chmod the host's own files"
assert os.access(T / "claude/hooks/aodd-hooks", os.X_OK)                 # its own hooks stay executable
assert not (T / "claude/scripts/git-hooks").exists(), "repo git hooks are never installed (they would clobber the host's own)"

# --- optional modules --------------------------------------------------------------------------
assert not (T / "claude/hooks/memory-recall.py").exists() and not (T / "claude/scripts/install-schedules.py").exists()   # core only by default
assert (T / "claude/hooks/aodd-hooks").is_file() and not (T / "claude/hooks/_aodd_secrets.py").exists()   # dead duplicate dropped
# memory vault: AODD_VAULT_REPO / AODD_COMPANY_ROOTS set in the shell are written to settings.json env; none = inert
vault_dir = T / "vault-repo"; vault_dir.mkdir()
mv = T / "mv"
mvenv = {"CLAUDE_HOME": str(mv / "c"), "AODD_HOME": str(mv / "a"), "AODD_LAUNCHAGENTS_DIR": str(mv / "la"),
         "AODD_VAULT_REPO": str(vault_dir), "AODD_COMPANY_ROOTS": str(T / "co"), "AODD_PERSONAL_ROOT": ""}
out_v = run("--with", "memory", extra=mvenv)
assert "vault repo:" in out_v, out_v
st_v = json.loads((mv / "c/settings.json").read_text())["env"]
assert st_v["AODD_VAULT_REPO"] == str(vault_dir) and st_v["AODD_COMPANY_ROOTS"] == str(T / "co") and "AODD_PERSONAL_ROOT" not in st_v
mi = T / "mi"
out_i = run("--with", "memory", extra={**mvenv, "AODD_VAULT_REPO": "", "AODD_COMPANY_ROOTS": "", "CLAUDE_HOME": str(mi / "c"), "AODD_HOME": str(mi / "a")})
assert "inert" in out_i and "AODD_VAULT_REPO" not in json.loads((mi / "c/settings.json").read_text()).get("env", {})

out = run("--dry-run", "--all")
assert "modules core memory schedules" in out and "rea     setup --client claude_code --dry-run" in out and "schedule agent-ops" in out and "delegation" not in next(l for l in out.splitlines() if l.startswith("modules"))   # no delegation module (the core delegation-nudge hook is fine)
bad = subprocess.run(["bash", str(ROOT / "install.sh"), "--with", "nope"], capture_output=True, text=True, env=env)
assert bad.returncode == 2 and "unknown module" in bad.stderr
M = T / "m"
menv = {"CLAUDE_HOME": str(M / "c"), "AODD_HOME": str(M / "a"), "AODD_LAUNCHAGENTS_DIR": str(M / "la")}
out = run("--with", "memory", extra=menv)
assert (M / "c/skills/memory/SKILL.md").is_file() and not (M / "c/hooks/memory-recall.py").exists()   # the module ships its skill; its hooks are the binary
old = subprocess.run(["bash", str(ROOT / "install.sh"), "--with", "agent-memory"], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                      env={**env, **menv})   # the old module name still works, silently
assert old.returncode == 0 and "agent-memory" not in old.stdout + old.stderr, old.stderr
assert (M / "c/skills/memory/SKILL.md").is_file()
assert not (M / "c/scripts/install-schedules.py").exists()                       # schedules not chosen -> not installed
st = json.loads((M / "c/settings.json").read_text())
assert {"UserPromptSubmit", "SessionStart"} <= set(st["hooks"]) and st["env"] == {"AODD_HOME": str(M / "a")}
run("--with", "agent-memory,schedules,rea", extra=menv)                            # old name = alias; add modules later
assert (M / "c/scripts/install-schedules.py").is_file() and (M / "c/schedules/jobs.json").is_file() and (M / "c/scripts/aodd_job.py").is_file()
snap = {p: p.read_bytes() for p in (M / "c").rglob("*") if p.is_file()}
second = run("--all", extra=menv)                                                # idempotent: nothing changes, no new .aodd-bak
assert snap == {p: p.read_bytes() for p in (M / "c").rglob("*") if p.is_file()}, "second run changed files"
assert "UPDATE" not in second and "would register" not in second
assert not list((M / "la").glob("*")), "schedules installer must not write launch agents under AODD_SCHEDULES_DRY_RUN"
assert not (M / "c/skills/reverse-engineer-anything").exists()                   # rea is optional: --all / --with rea only runs its setup
assert "setup --client claude_code --yes" in REA_LOG.read_text()
# core-only does not install rea or run rea setup
REA_LOG.write_text("")
run("--core-only", extra={"CLAUDE_HOME": str(M / "c-noreq")})
assert not (M / "c-noreq/skills/reverse-engineer-anything/SKILL.md").exists()
assert "setup --client" not in REA_LOG.read_text()
# REA owns its skill (`rea setup` writes it): no install run copies, overwrites, prunes or drift-checks it
R = T / "rea-owned"
renv = {"CLAUDE_HOME": str(R / "c"), "GEMINI_HOME": str(R / "g"), "AGY_HOME": str(R / "g/antigravity-cli")}
rea_skill = R / "c/skills/reverse-engineer-anything/SKILL.md"
run("--core-only", extra=renv)
rea_skill.parent.mkdir(parents=True)
rea_skill.write_text("written by rea\n")
manifest = R / "c/.aodd-installed-files"
manifest.write_text(manifest.read_text() + "skills/reverse-engineer-anything/SKILL.md\nskills/retired/SKILL.md\n")   # as left by 0.21.2 and older
(R / "c/skills/retired").mkdir()
(R / "c/skills/retired/SKILL.md").write_text("old\n")
for args in (("--with", "memory"), ("--with", "rea", "--agy"), ("--core-only",)):
    run(*args, extra=renv)
    assert rea_skill.read_text() == "written by rea\n", args
    assert "reverse-engineer-anything" not in manifest.read_text(), args
assert not (R / "c/skills/retired/SKILL.md").exists()                            # other retired files are still pruned
assert not (R / "g/antigravity-cli/skills/reverse-engineer-anything").exists()
rc, out = run_rc("--check", extra=renv)
assert rc == 0 and "no drift" in out, out
# a user's own env value is kept, and no env is written when nothing is set
run("--core-only", extra={"CLAUDE_HOME": str(M / "c2")})
assert "env" not in json.loads((M / "c2/settings.json").read_text())
json.dump({"env": {"AODD_HOME": "/mine"}}, open(M / "c2/settings.json", "w"))
assert "kept" in run("--core-only", extra={"CLAUDE_HOME": str(M / "c2"), "AODD_HOME": str(M / "other")})
assert json.loads((M / "c2/settings.json").read_text())["env"]["AODD_HOME"] == "/mine"
print("ok")

# --- --no-backup: an UPDATE over differing files leaves no .aodd-bak anywhere ---------------------
N = T / "nb"
nenv = {"CLAUDE_HOME": str(N / "c"), "CODEX_HOME": str(N / "x"), "AGY_HOME": str(N / "g/antigravity-cli")}
for f in ("c/skills/ai-sdlc/SKILL.md", "c/settings.json", "x/AGENTS.md", "x/hooks.json", "g/AGENTS.md", "g/antigravity-cli/skills/ai-sdlc/SKILL.md"):
    (N / f).parent.mkdir(parents=True, exist_ok=True); (N / f).write_text("{}" if f.endswith(".json") else "mine\n")
out = run("--no-backup", "--codex", "--agy", extra=nenv)
assert "UPDATE" in out and not list(N.rglob("*.aodd-bak")), list(N.rglob("*.aodd-bak"))
# An UPDATE replaces the file (new inode) instead of rewriting it: macOS kills a signed binary rewritten in place.
upd = N / "c/skills/ai-sdlc/SKILL.md"
upd.write_text("changed again\n"); ino = upd.stat().st_ino
run("--no-backup", "--codex", "--agy", extra=nenv)
assert upd.stat().st_ino != ino and upd.read_text() != "changed again\n" and not list(N.rglob("*.aodd-new")), "UPDATE must replace, not overwrite"
print("ok - install self-test passed (incl. --no-backup)")

# --- drift: a non-terminal re-run keeps an installed Codex current; --check reports drift; a bare home stays untouched ---
D = T / "drift"
denv = {"CLAUDE_HOME": str(D / "c"), "CODEX_HOME": str(D / "x"), "AGY_HOME": str(D / "g/antigravity-cli")}
run("--core-only", "--codex", extra=denv)
rc, out = run_rc("--check", extra=denv)
assert rc == 0 and "no drift" in out and "DRIFT" not in out, out
stale = D / "x/hooks/_aodd_paths.py"
stale.write_text("old copy")
rc, out = run_rc("--check", extra=denv)
assert rc == 1 and f"DRIFT   {stale}" in out and str(D / "c") not in out.split("DRIFT")[1], out
assert stale.read_text() == "old copy"                                         # --check copies nothing
out = run("--core-only", extra=denv)                                           # no --codex, not a terminal
assert "Codex: existing install found, updating it" in out, out
assert stale.read_text() == (ROOT / "hooks/_aodd_paths.py").read_text()
assert run_rc("--check", extra=denv)[0] == 0
E = T / "drift-none"; (E / "x").mkdir(parents=True); (E / "x/AGENTS.md").write_text("# mine\n")
out = run("--core-only", extra={"CLAUDE_HOME": str(E / "c"), "CODEX_HOME": str(E / "x"), "AGY_HOME": str(E / "g/antigravity-cli")})
assert "updating it" not in out and not (E / "x/hooks").exists() and (E / "x/AGENTS.md").read_text() == "# mine\n"   # never installed: not added
G = T / "agy-detect"; (G / "g/antigravity-cli/hooks").mkdir(parents=True); (G / "g/antigravity-cli/hooks/_aodd_paths.py").write_text("# old\n")
out = run("--core-only", extra={"CLAUDE_HOME": str(G / "c"), "CODEX_HOME": str(G / "x"), "AGY_HOME": str(G / "g/antigravity-cli")})
assert "Antigravity: existing install found, updating it" in out, out   # detected by the marker every agy install writes
print("ok - drift fix and --check")

# agent detection: a fake PATH and HOME decide what is found; a non-terminal run never adds a target by itself
fake = T / "fakebin"; fake.mkdir()
for b in ("codex", "hermes", "opencode"):
    (fake / b).write_text("#!/bin/sh\n"); (fake / b).chmod(0o755)
(T / "fakehome/.cursor").mkdir(parents=True)
det = {"PATH": f"{fake}:/usr/bin:/bin", "HOME": str(T / "fakehome"), "CODEX_HOME": str(T / "fakehome/.codex")}
out = run("--detect", extra=det)
assert "found: codex cursor opencode hermes" in out, out
assert "no installer yet for: cursor opencode hermes" in out and "warn    no agy" not in out
assert "install into" not in out  # --detect only prints
out = run("--dry-run", "--core-only", extra=det)
assert "add --codex" in out and "(codex)" not in out, out
out = run("--detect", extra={"PATH": "/usr/bin:/bin", "HOME": str(T / "fakehome")})
assert "warn    no agy or codex CLI" in out, out

# --- project mode: the same files under one repository's .claude/, nothing machine-wide ----------
def repo(name, files):
    r = T / "projects" / name
    r.mkdir(parents=True)
    subprocess.run(["git", "init", "-q", str(r)], check=True)
    for rel, text in files.items():
        (r / rel).parent.mkdir(parents=True, exist_ok=True)
        (r / rel).write_text(text)
    return r


def tree(*roots):  # every file in the repos (not .git): equal before and after means nothing changed
    return {p: p.read_bytes() for r in roots for p in r.rglob("*") if p.is_file() and ".git" not in p.relative_to(r).parts}


SKILL_HOOK = {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": "python3 .claude/hooks/skill-trigger.py"}]}]}
alpha = repo("alpha", {".claude/settings.json": json.dumps({"hooks": SKILL_HOOK}), "AGENTS.md": "# mine\n", "CLAUDE.md": "@AGENTS.md\n"})
beta = repo("beta", {".claude/aidlc.json": '{"artifactPath": "agent-memory/plans"}\n'})
gamma = repo("gamma", {"CLAUDE.md": "# guidelines\n"})
REPOS = [alpha, beta, gamma]
flags = [f for r in REPOS for f in ("--project", str(r))]
LA = {"AODD_LAUNCHAGENTS_DIR": str(T / "la-proj"), "CLAUDE_HOME": str(T / "no-global-project-home")}
global_before = {p: p.read_bytes() for p in (T / "claude").rglob("*") if p.is_file()}
out = run(*flags, extra=LA)
assert "skip    schedules and rea" in out and not list((T / "la-proj").glob("*"))
assert {p: p.read_bytes() for p in (T / "claude").rglob("*") if p.is_file()} == global_before, "the Claude home is read, never written"

settings = (alpha / ".claude/settings.json").read_text()
ours = [h["command"] for ev in json.loads(settings)["hooks"].values() for g in ev for h in g["hooks"] if "$CLAUDE_PROJECT_DIR" in h["command"]]
assert len(ours) == 8 and all('CLAUDE_HOME="$CLAUDE_PROJECT_DIR/.claude"' in c for c in ours), ours   # dispatch (5) + memory (3): the same set in every repo
assert "skill-trigger.py" in settings                                                                    # the repo's own hook stays
assert "aodd-hooks" in settings and "dispatch PreToolUse" in settings
assert str(T) not in settings                                                                            # committable: no machine path
smoke = next(c for c in ours if "memory recall" in c)  # the Rust binary
assert subprocess.run(["sh", "-c", smoke], env={**env, "CLAUDE_PROJECT_DIR": str(gamma)}, input="{}", capture_output=True, text=True).returncode == 0
no_dir = {k: v for k, v in env.items() if k != "CLAUDE_PROJECT_DIR"}
assert subprocess.run(["sh", "-c", smoke], env=no_dir, input="{}", capture_output=True, text=True).returncode == 0, "no project dir: fail-open"

assert (beta / ".claude/aidlc.json").read_text() == '{"artifactPath": "agent-memory/plans"}\n'         # a repo's own files are not touched
assert (beta / ".claude/hooks/aodd-hooks").is_file() and (gamma / ".claude/skills/ai-sdlc/SKILL.md").is_file()
assert (gamma / "CLAUDE.md").read_text() == "# guidelines\n@AGENTS.md\n"          # the import is appended, the guidelines kept
assert (alpha / "CLAUDE.md").read_text() == "@AGENTS.md\n" and (beta / "CLAUDE.md").read_text() == "@AGENTS.md\n"   # already imported / created
ag = (alpha / "AGENTS.md").read_text()
assert ag.startswith("# mine\n") and ag.count("<!-- aodd:begin -->") == 1 and "this repo's .claude/ folder" in ag
# project mode writes a pointer, not the contract: Claude already auto-loads .claude/rules/ai-sdlc-workflow.md
wf_text = (ROOT / "rules/ai-sdlc-workflow.md").read_text()
blk = ag[ag.index("<!-- aodd:begin -->"):ag.index("<!-- aodd:end -->") + len("<!-- aodd:end -->")]
assert len(blk.encode()) < 600 and ".claude/rules/ai-sdlc-workflow.md" in blk, blk
assert next(l for l in wf_text.splitlines() if l.startswith("# ")) not in ag and (alpha / ".claude/rules/ai-sdlc-workflow.md").is_file()
assert (alpha / ".gitignore").read_text() == "__pycache__/\n" and (gamma / ".gitignore").read_text() == "__pycache__/\n"
assert not list((T / "projects").rglob("*.aodd-bak")), "git is the backup: no .aodd-bak inside a repo"
snap = tree(*REPOS)
second = run(*flags, extra=LA)
assert tree(*REPOS) == snap and ": registered" not in second and "UPDATE" not in second, second

old_block = repo("oldblock", {"AGENTS.md": "# top\n\n<!-- aodd:begin -->\n> old header\n\n" + wf_text + "\n<!-- aodd:end -->\n\n# bottom\n"})
run("--project", str(old_block), "--core-only", extra=LA)
ob = (old_block / "AGENTS.md").read_text()
assert ob.startswith("# top\n") and ob.endswith("# bottom\n") and ob.count("<!-- aodd:begin -->") == 1 and len(ob.encode()) < 900   # the old inlined block is replaced in place
assert ".claude/rules/ai-sdlc-workflow.md" in ob and "old header" not in ob

fresh = repo("fresh", {"AGENTS.md": "# fresh\n"})
run("--dry-run", "--project", str(fresh))
assert tree(fresh) == {fresh / "AGENTS.md": b"# fresh\n"} and not (fresh / ".claude").exists()

lite = repo("lite", {})
run("--project", str(lite), "--core-only")
assert not (lite / ".claude/hooks/memory-recall.py").exists() and (lite / ".claude/hooks/aodd-hooks").is_file()
out = run("--project", str(lite), "--with", "schedules", extra=LA)
assert "skip    schedules" in out and not (lite / ".claude/scripts/install-schedules.py").exists() and not list((T / "la-proj").glob("*"))

home = T / "home"
(home / "work").mkdir(parents=True)
subprocess.run(["git", "init", "-q", str(home / "work/acme")], check=True)
COMPANY = {"AODD_COMPANY_PATHS": str((home / "work").resolve()) + "/*"}
company = subprocess.run(["bash", str(ROOT / "install.sh"), "--project", str(home / "work/acme")], capture_output=True, text=True, env={**env, **COMPANY})
assert company.returncode == 2 and "company work" in company.stderr and not (home / "work/acme/.claude").exists()
run("--project", str(home / "work/acme"), extra={**COMPANY, "AODD_ALLOW_COMPANY": "1"})   # explicit override
assert (home / "work/acme/.claude/hooks/aodd-hooks").is_file()
plain = T / "plain"
plain.mkdir()
notgit = subprocess.run(["bash", str(ROOT / "install.sh"), "--project", str(plain)], capture_output=True, text=True, env=env)
assert notgit.returncode == 2 and "not a git repository" in notgit.stderr and not (plain / ".claude").exists()

# --- single always-loaded rule: import, old-import swap, claudeMdExcludes, Codex inline ----------------
W = T / "wf"
wenv = {"CLAUDE_HOME": str(W / "c"), "CODEX_HOME": str(W / "x")}
run("--claude-md", "--codex", extra=wenv)
router = W / "router"
router.mkdir(parents=True)
(router / "CLAUDE.md").write_text("@AGENTS.md\n")
(router / "AGENTS.md").write_text("Conditional routing: ai-sdlc-workflow.md\n")
run("--core-only", extra={"CLAUDE_HOME": str(router)})
assert (router / "CLAUDE.md").read_text() == "@AGENTS.md\n"
cm = (W / "c/CLAUDE.md").read_text()
assert cm.count("@rules/ai-sdlc-workflow.md") == 1 and "@rules/aodd.md" not in cm                      # (a)
(W / "c2").mkdir()
(W / "c2/CLAUDE.md").write_text("# mine\n@rules/aodd.md\nkeep me\n")
run("--claude-md", extra={"CLAUDE_HOME": str(W / "c2")})
cm2 = (W / "c2/CLAUDE.md").read_text()
assert cm2 == "# mine\n@rules/ai-sdlc-workflow.md\nkeep me\n", cm2                                      # (b) replaced in place
run("--claude-md", extra={"CLAUDE_HOME": str(W / "c2")})
assert (W / "c2/CLAUDE.md").read_text() == cm2
(W / "c3").mkdir()
json.dump({"claudeMdExcludes": ["mine/**", "**/rules/ai-sdlc-workflow.md"]}, open(W / "c3/settings.json", "w"))
run("--core-only", extra={"CLAUDE_HOME": str(W / "c3")})
ex = json.loads((W / "c3/settings.json").read_text())["claudeMdExcludes"]                             # (c)
assert "mine/**" in ex and "**/rules/ai-sdlc-workflow.md" in ex and "**/rules/ai-sdlc/**" in ex and "**/rules/coding/**" in ex and "**/rules/compact.md" in ex
assert len(ex) == len(set(ex))
snap = (W / "c3/settings.json").read_text()
assert "claudeMdExcludes" not in run("--core-only", extra={"CLAUDE_HOME": str(W / "c3")}) and (W / "c3/settings.json").read_text() == snap
assert not (W / "c3/CLAUDE.md").exists(), "excluded workflow must not be appended to CLAUDE.md"
ag = (W / "x/AGENTS.md").read_text()                                                                   # (d)
wf = (ROOT / "rules/ai-sdlc-workflow.md").read_text().rstrip("\n")
assert wf in ag and "# AODD: the operating contract" not in ag
# hook guard: every registered command exits 0 when its file is gone; an old unguarded entry is upgraded in place
G = W / "guard"
GH = str(G / "hooks")
def hook_cmds(path):
    return [h["command"] for ev in json.loads(Path(path).read_text())["hooks"].values() for g in ev for h in g["hooks"]]
G.mkdir()
old = {"hooks": {
    "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "echo mine"}]}],
    "Stop": [{"matcher": "*", "hooks": [{"type": "command", "command": f'python3 "{GH}/done-gate.py"'}]}]}}
json.dump(old, open(G / "settings.json", "w"))
run("--core-only", extra={"CLAUDE_HOME": str(G)})
cmds = hook_cmds(G / "settings.json")
mine_ok = [c for c in cmds if c == "echo mine"]
ours = [c for c in cmds if c != "echo mine"]
assert len(mine_ok) == 1 and ours and all('[ -x "$f" ] ||' in c for c in ours), [c for c in ours if "[ -x" not in c]
start = [c for c in ours if c.endswith("dispatch Stop")]
assert len(start) == 1 and "exit 0" in start[0]
# a missing binary fails open, and the Stop hook says so (as JSON Claude Code shows the user)
gone = subprocess.run(["bash", "-c", start[0].replace(str(G), str(T / "no-such-home"))], capture_output=True, text=True)
assert gone.returncode == 0 and json.loads(gone.stdout)["systemMessage"].startswith("aodd-hooks binary is missing"), gone.stdout
assert all(c.count("systemMessage") == 0 for c in ours if c is not start[0])
assert sum("dispatch PreToolUse" in c for c in cmds) == 1
assert sum("dispatch Stop" in c for c in cmds) == 1
assert sum("done-gate.py" in c for c in cmds) == 0
snap = (G / "settings.json").read_text()
run("--core-only", extra={"CLAUDE_HOME": str(G)})
assert (G / "settings.json").read_text() == snap                                            # idempotent
fresh = W / "guard-fresh"; fresh.mkdir()
run("--core-only", extra={"CLAUDE_HOME": str(fresh)})
assert all('[ -x "$f" ] ||' in c and "exit 0" in c for c in hook_cmds(fresh / "settings.json"))
print("ok - single-rule install checks passed")

# [TS-0102] [BE-IT] a project upgrade retires legacy rules and inherits active global hooks.
shared = T / "shared-home"
run("--core-only", "--claude-md", extra={"CLAUDE_HOME": str(shared)})
upgrade = repo("upgrade", {".claude/rules/aodd.md": "legacy contract\n",
    ".claude/rules/ai-sdlc-workflow.md": "legacy workflow\n",
    "AGENTS.md": "# project\n<!-- aodd:begin -->old<!-- aodd:end -->\n"})
run("--project", str(upgrade), "--core-only", extra={"CLAUDE_HOME": str(T / "absent-home")})
# First install without a global home registers local hooks; upgrading must remove those too.
run("--project", str(upgrade), "--core-only", extra={"CLAUDE_HOME": str(shared)})
assert not (upgrade / ".claude/rules/aodd.md").exists()
assert not (upgrade / ".claude/rules/ai-sdlc-workflow.md").exists()
assert (upgrade / ".claude/rules/aodd.md.aodd-bak").read_text() == "legacy contract\n"
assert "aodd:begin" not in (upgrade / "AGENTS.md").read_text()
assert not hook_cmds(upgrade / ".claude/settings.json")
snap = tree(upgrade)
run("--project", str(upgrade), "--core-only", extra={"CLAUDE_HOME": str(shared)})
assert tree(upgrade) == snap
print("ok - global/project cleanup regression")

# --- Codex and agy hook commands inline set vault env vars and omit unset ones ---
V = T / "vault-env"
def agy_cmds(path):
    block = json.loads(Path(path).read_text())["aodd-guardrails"]
    return [
        h["command"]
        for ev in block.values()
        for g in ev
        for h in (g["hooks"] if "hooks" in g else [g])
    ]

venv_unset = {"GEMINI_HOME": str(V / "u-g"), "CLAUDE_HOME": str(V / "u-c"), "CODEX_HOME": str(V / "u-x"), "AGY_HOME": str(V / "u-g/antigravity-cli")}
run("--core-only", "--codex", "--agy", extra=venv_unset)
for cmds in (hook_cmds(V / "u-x/hooks.json"), agy_cmds(V / "u-g/config/hooks.json")):
    assert cmds and all("AODD_VAULT_REPO=" not in c and "AODD_PERSONAL_ROOT=" not in c for c in cmds), cmds

venv_set = {
    "GEMINI_HOME": str(V / "s-g"),
    "CLAUDE_HOME": str(V / "s-c"), "CODEX_HOME": str(V / "s-x"), "AGY_HOME": str(V / "s-g/antigravity-cli"),
    "AODD_VAULT_REPO": "/tmp/my vault", "AODD_VAULT_REMOTE": "git@example.com:vault.git",
    "AODD_PERSONAL_ROOT": "/tmp/personal", "AODD_COMPANY_ROOTS": "/tmp/corp1:/tmp/corp2",
}
run("--core-only", "--codex", "--agy", extra=venv_set)
agy_block = json.loads((V / "s-g/config/hooks.json").read_text())["aodd-guardrails"]
assert {"SessionStart", "PreToolUse", "PostToolUse", "Stop"} <= set(agy_block), agy_block.keys()
assert any("agy start" in h["command"] for h in agy_block["SessionStart"]), agy_block["SessionStart"]
for cmds in (hook_cmds(V / "s-x/hooks.json"), agy_cmds(V / "s-g/config/hooks.json")):
    assert cmds, "no hook commands"
    for c in cmds:
        for k in ("AODD_VAULT_REPO=", "AODD_VAULT_REMOTE=", "AODD_PERSONAL_ROOT=", "AODD_COMPANY_ROOTS="):
            assert k in c, f"missing {k} in {c}"
        assert "'/tmp/my vault'" in c, c
print("ok - codex and agy vault env forwarding")


# Manifest pruning: only files an earlier install of this package placed, and only when no longer shipped.
P = T / "prune"
pe = {"CLAUDE_HOME": str(P)}
run("--core-only", extra=pe)
assert (P / ".aodd-installed-files").is_file()
(P / "rules/legacy-user.md").write_text("mine")           # (c) no manifest listing it: never pruned
gone = P / "rules/gone-upstream.md"; gone.write_text("old")
with open(P / ".aodd-installed-files", "a") as m:         # (a) shipped by an earlier install, removed upstream since
    m.write("rules/gone-upstream.md\n")
out = run("--core-only", extra=pe)
assert not gone.exists() and "PRUNE" in out, out
assert (P / "rules/legacy-user.md").read_text() == "mine"  # (b) user file in the same dir kept
assert "rules/gone-upstream.md" not in (P / ".aodd-installed-files").read_text()
Q = T / "prune-first"                                      # (c) first run without a manifest prunes nothing
(Q / "rules").mkdir(parents=True); (Q / "rules/stale.md").write_text("x")
assert "PRUNE" not in run("--core-only", extra={"CLAUDE_HOME": str(Q)}) and (Q / "rules/stale.md").exists()
assert (Q / ".aodd-installed-files").is_file()
A = T / "prune-agy/antigravity-cli"                        # Antigravity's own installer follows the same rules
ae = {"CLAUDE_HOME": str(T / "prune-agy/c"), "GEMINI_HOME": str(T / "prune-agy"), "AGY_HOME": str(A)}
(A / "skills/gone").mkdir(parents=True)
(A / "skills/gone/SKILL.md").write_text("old"); (A / "skills/gone/mine.md").write_text("mine")
(A / "skills/gone-too").mkdir(); (A / "skills/gone-too/SKILL.md").write_text("old")
out = run("--core-only", "--agy", extra=ae)
assert "PRUNE" not in out and (A / "skills/gone/SKILL.md").exists(), out      # no manifest yet: prunes nothing
listed = (A / ".aodd-installed-files").read_text().splitlines()
assert "skills/ai-sdlc/SKILL.md" in listed and "hooks/_aodd_paths.py" in listed and not any("gone" in f for f in listed)
with open(A / ".aodd-installed-files", "a") as m:
    m.write("skills/gone/SKILL.md\nskills/gone-too/SKILL.md\n../c/skills/ai-sdlc/SKILL.md\n")
run("--core-only", "--agy", "--dry-run", extra=ae)
assert (A / "skills/gone/SKILL.md").exists(), "a dry run must not prune"
out = run("--core-only", "--agy", extra=ae)
assert not (A / "skills/gone/SKILL.md").exists() and not (A / "skills/gone-too").exists(), out
assert (A / "skills/gone/mine.md").read_text() == "mine" and (T / "prune-agy/c/skills/ai-sdlc/SKILL.md").exists()
assert (A / ".aodd-installed-files").read_text().splitlines() == listed
print("ok - installer manifest pruning")

# Tree copy: an executable source stays executable; a copy that fails stops the installer with a message.
X = T / "copy home"                                        # a path with a space
run("--core-only", extra={"CLAUDE_HOME": str(X / "ok")})
assert os.access(X / "ok/scripts/audit.py", os.X_OK) and not os.access(X / "ok/scripts/check_html.py", os.X_OK)
(X / "bad").mkdir()
(X / "bad/skills").write_text("a file where the folder belongs")
p = subprocess.run(["bash", str(ROOT / "install.sh"), "--core-only"], capture_output=True, text=True,
                   stdin=subprocess.DEVNULL, env={**env, "CLAUDE_HOME": str(X / "bad")})
assert p.returncode != 0 and "error   could not copy skills" in p.stderr and "Traceback" not in p.stderr, p.stderr
assert "state   " not in p.stdout, p.stdout
print("ok - tree copy mode and failure")
