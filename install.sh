#!/usr/bin/env bash
# Install aodd-aisdlc into a Claude Code home (default ~/.claude, override with CLAUDE_HOME).
#   ./install.sh --check   # copies nothing: DRIFT <file> for each installed file that differs from this checkout; exit 1 on drift
#   ./install.sh [--dry-run] [--detect] [--no-backup] [--claude-md] [--codex] [--agy] [--with memory,schedules,rea | --all | --core-only] [--yes]
#   ./install.sh --project <repo> [--project <repo> ...] [--dry-run] [--with memory | --core-only]   # per repository, see below
# Project mode: the same files go into <repo>/.claude/, hooks are registered in its settings.json with paths
# relative to $CLAUDE_PROJECT_DIR (committable), AGENTS.md gets the aodd block (Codex / Antigravity read it), and
# the machine-wide parts (schedules, rea, Codex, Antigravity) are skipped. Every repo gets the same files, hooks and
# block, so the result is identical wherever it runs. Paths matching AODD_COMPANY_PATHS are refused unless AODD_ALLOW_COMPANY=1. Backups are off (git is the backup).
# Core (always): skills, agents, rules, hooks, scripts, docs; hooks registered in settings.json (additive,
# idempotent, fail-open). Optional modules (optional/<name>/): memory, schedules, rea. Asked one by one
# when run in a terminal; --with / --all / --core-only answer for you, --yes asks nothing (default: core only,
# default schedule times). Add a module later by re-running with --with <name>.
# Agents: the coding agents on this machine are detected (binary on PATH, or its home dir) and listed. In a
# terminal, each supported one found (Codex, Antigravity) is offered; --codex / --agy choose without asking, and a
# non-terminal run (e.g. the post-merge hook) never adds a new one by itself, but updates one that already has an aodd
# install (so a re-run never leaves Codex or Antigravity behind). --detect only prints the list.
# --codex also installs into ${CODEX_HOME:-~/.codex}: the same files, the two rules inlined in AGENTS.md (the rest of rules/ is copied and read by path)
# between aodd:begin/aodd:end markers (Codex has no @import), hooks in hooks.json.
# An existing file that differs is printed as UPDATE and its old content is kept next to it as
# <file>.aodd-bak (--no-backup or AODD_NO_BACKUP=1: no .aodd-bak files at all). Nothing is ever deleted, host files are never chmod'ed, repo git-hooks are not installed.
# Paths: AODD_* variables you have set in the environment are written to settings.json "env" (unset ones
# stay at their defaults, see hooks/_aodd_paths.py).
set -euo pipefail

DRY=0; CHECK=0; DRIFT=0; DETECT=0; AGENTS_SET=0; CLAUDE_MD=1; CODEX_ON=0; AGY_ON=0; YES=0; MODS_SET=0; CORE_ONLY=0; REA_KEPT=0; MODS=""
ALL_MODULES="memory schedules rea"
ORIG=("$@"); PROJECTS=()
add_mod() { case " $MODS " in *" $1 "*) ;; *) MODS="${MODS:+$MODS }$1" ;; esac; }
has_mod() { case " $MODS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
while [ $# -gt 0 ]; do
  a="$1"; shift
  case "$a" in
    --project) [ $# -gt 0 ] || { echo "--project needs a repository path" >&2; exit 2; }; PROJECTS+=("$1"); shift ;;
    --dry-run) DRY=1 ;;
    --no-backup) export AODD_NO_BACKUP=1 ;;
    --claude-md) CLAUDE_MD=1 ;;
    --detect) DETECT=1 ;;
    --check) CHECK=1; DRY=1 ;;
    --codex) CODEX_ON=1; AGENTS_SET=1 ;;
    --agy) AGY_ON=1; AGENTS_SET=1 ;;
    --yes|-y) YES=1 ;;
    --all) MODS_SET=1; for m in $ALL_MODULES; do add_mod "$m"; done ;;
    --core-only) MODS_SET=1; CORE_ONLY=1 ;;
    --with) [ $# -gt 0 ] || { echo "--with needs a list" >&2; exit 2; }; MODS_SET=1
      for m in $(echo "$1" | tr ',' ' '); do
        [ "$m" = agent-memory ] && m=memory  # old module name, accepted silently for one more minor release
        case " $ALL_MODULES " in *" $m "*) add_mod "$m" ;; *) echo "unknown module: $m (modules: $ALL_MODULES)" >&2; exit 2 ;; esac
      done; shift ;;
    -h|--help) sed -n '2,23p' "$0"; exit 0 ;;
    *) echo "unknown option: $a" >&2; exit 2 ;;
  esac
done

SRC="$(cd "$(dirname "$0")" && pwd)"

# ---- project mode: one child run per repository (AODD_PROJECT_ROOT tells the child which) -------------
company_path() {  # company_path <resolved dir>: true when it matches a glob in AODD_COMPANY_PATHS (colon-separated, set in your shell; none by default)
  local g
  while IFS= read -r g; do
    [ -n "$g" ] && case "$1" in $g) return 0 ;; esac
  done < <(printf '%s\n' "${AODD_COMPANY_PATHS:-}" | tr ':' '\n')
  return 1
}
if [ "${#PROJECTS[@]}" -gt 0 ] && [ -z "${AODD_PROJECT_ROOT:-}" ]; then
  RC=0
  for p in "${PROJECTS[@]}"; do
    [ -d "$p" ] && [ -e "$p/.git" ] || { echo "skip    $p: not a git repository (project mode deploys into repositories)" >&2; RC=2; continue; }
    p="$(cd "$p" && pwd -P)"
    if company_path "$p"; then
      [ "${AODD_ALLOW_COMPANY:-0}" = 1 ] || { echo "skip    $p: company work stays out of AODD (set AODD_ALLOW_COMPANY=1 to override)" >&2; RC=2; continue; }
    fi
    echo "project $p"
    AODD_PROJECT_ROOT="$p" bash "$0" ${ORIG[@]+"${ORIG[@]}"} || RC=$?
  done
  exit "$RC"
fi
PROJECT_ROOT="${AODD_PROJECT_ROOT:-}"
if [ -n "$PROJECT_ROOT" ]; then
  export AODD_NO_BACKUP=1   # git is the backup
  [ "$MODS_SET" = 1 ] || add_mod memory   # full by default: every module that works per repository
  MODS=$(for m in $MODS; do [ "$m" = schedules ] || [ "$m" = rea ] || printf '%s ' "$m"; done); MODS="${MODS% }"
  MODS_SET=1; AGENTS_SET=1; CODEX_ON=0; AGY_ON=0   # Codex, Antigravity and the schedules/rea steps are machine-wide
  [ "$CLAUDE_MD" = 1 ] && echo "note    --claude-md has no effect in project mode (AGENTS.md is written instead)"
  echo "skip    schedules and rea: machine-wide (crontab, LaunchAgents, the rea MCP entry); run ./install.sh once for those"
fi

# ---- agent detection -----------------------------------------------------------------------------
# name|binaries|home dir (relative to $HOME, "-" for none). Supported targets: claude, codex, agy.
AGENTS_TABLE="claude|claude claude-code|.claude
codex|codex codex-cli|.codex
agy|agy antigravity antigravity-cli|.gemini/antigravity-cli
cursor|cursor-agent cursor-cli|.cursor
copilot|copilot copilot-cli github-copilot|.copilot
opencode|opencode|.config/opencode
hermes|hermes|.hermes
kiro|kiro kiro-cli|.kiro
aider|aider|-
goose|goose|-
grok|grok grok-cli|-
pi|pi pi-cli|-
openclaw|openclaw openclaude|-"
FOUND=""
while IFS='|' read -r name bins dir; do
  hit=0
  for b in $bins; do command -v "$b" >/dev/null 2>&1 && { hit=1; break; }; done
  [ "$hit" = 0 ] && [ "$dir" != - ] && [ -d "$HOME/$dir" ] && hit=1
  [ "$hit" = 1 ] && FOUND="${FOUND:+$FOUND }$name"
done <<< "$AGENTS_TABLE"
found() { case " $FOUND " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
echo "agents  found: ${FOUND:-none}"
OTHER=""; for a in $FOUND; do case "$a" in claude|codex|agy) ;; *) OTHER="${OTHER:+$OTHER }$a" ;; esac; done
[ -n "$OTHER" ] && echo "agents  no installer yet for: $OTHER"
found agy || found codex || echo "warn    no agy or codex CLI: scripts/audit.py will only have Claude auditors available"
[ "$DETECT" = 1 ] && exit 0
GLOBAL_HOME="${CLAUDE_HOME:-$HOME/.claude}"
export AODD_GLOBAL_HOME="$GLOBAL_HOME"
INHERIT_WORKFLOW=0
[ -n "$PROJECT_ROOT" ] && [ -f "$GLOBAL_HOME/rules/ai-sdlc-workflow.md" ] && INHERIT_WORKFLOW=1
DEST="${CLAUDE_HOME:-$HOME/.claude}"
[ -n "$PROJECT_ROOT" ] && DEST="$PROJECT_ROOT/.claude"
[ "$DRY" = 1 ] && echo "[dry-run] nothing will be written"
[ "$CHECK" = 1 ] || echo "install into: $DEST"

copy_file() {  # copy_file <src> <dest>
  local s="$1" d="$2"
  if [ "$CHECK" = 1 ]; then  # --check: same comparison, only report
    { [ -e "$d" ] && cmp -s "$s" "$d"; } || { echo "DRIFT   $d"; DRIFT=1; }
    return 0
  fi
  if [ -e "$d" ]; then
    if cmp -s "$s" "$d"; then return 0; fi
    if [ "${AODD_NO_BACKUP:-0}" = 1 ]; then echo "UPDATE  $d"; else
      echo "UPDATE  $d (old content kept as $d.aodd-bak)"
      [ "$DRY" = 1 ] || cp "$d" "$d.aodd-bak"
    fi
  else
    echo "NEW     $d"
  fi
  # Replace, never overwrite in place: macOS kills a signed binary whose file was rewritten under the same inode.
  [ "$DRY" = 1 ] || { mkdir -p "$(dirname "$d")"; cp "$s" "$d.aodd-new" && { if [ -x "$s" ]; then chmod +x "$d.aodd-new"; fi; mv -f "$d.aodd-new" "$d"; }; }
}

# copy_file for a whole file list in one process: python3 starts once per tree, not several tools per file.
# Keep the messages and the replace-by-rename in step with copy_file. Exit 3 = --check found drift.
read -r -d '' COPY_TREE_PY <<'PYCOPY' || true
import os, sys

src, dest, skip, check, dry, no_backup = sys.argv[1:]
files = [f for f in os.fsdecode(sys.stdin.buffer.read()).split("\n") if f and f != skip]
umask = os.umask(0)
os.umask(umask)


def say(line):
    sys.stdout.buffer.write(os.fsencode(line + "\n"))
    sys.stdout.buffer.flush()


def read(path):
    with open(path, "rb") as handle:
        return handle.read()


def same(a, b):  # like cmp -s: a file that cannot be read differs
    try:
        return read(a) == read(b)
    except OSError:
        return False


def write(path, data, mode):  # like cp: a new file gets the mode under the umask, an existing one keeps its own
    with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode & 0o777), "wb") as handle:
        handle.write(data)


drift = False
try:
    for name in files:
        s, d = src + "/" + name, dest + "/" + name
        exists = os.path.exists(d)
        differs = not (exists and same(s, d))
        if check == "1":
            if differs:
                say("DRIFT   " + d)
                drift = True
            continue
        if differs:
            if not exists:
                say("NEW     " + d)
            elif no_backup == "1":
                say("UPDATE  " + d)
            else:
                say(f"UPDATE  {d} (old content kept as {d}.aodd-bak)")
                if dry != "1":
                    write(d + ".aodd-bak", read(d), os.stat(d).st_mode)
            if dry != "1":
                os.makedirs(os.path.dirname(d), exist_ok=True)
                new = d + ".aodd-new"
                write(new, read(s), os.stat(s).st_mode)
                if os.access(s, os.X_OK):
                    os.chmod(new, os.stat(new).st_mode | (0o111 & ~umask))
                os.replace(new, d)
        if dry != "1":
            os.makedirs(dest, exist_ok=True)
            with open(dest + "/.aodd-installed-files.new", "ab") as manifest:
                manifest.write(os.fsencode(name + "\n"))
except OSError as error:
    sys.exit(f"error   copy failed: {error}")
sys.exit(3 if drift else 0)
PYCOPY

copy_tree() {  # copy_tree <relative dir> [dest root] [source root]: every file except tests and caches
  local rel="$1" list skip="" rc=0 DEST="${2:-$DEST}" SRC="${3:-$SRC}"
  [ -d "$SRC/$rel" ] || return 0
  list="$(cd "$SRC" && find "$rel" -type f ! -name 'test_*.py' ! -name '*.pyc' ! -path '*/__pycache__/*' ! -path '*/git-hooks/*' ! -name '.DS_Store' | sort)" ||
    { echo "error   cannot list the files under $SRC/$rel" >&2; exit 1; }
  [ "$INHERIT_WORKFLOW" = 1 ] && skip=rules/ai-sdlc-workflow.md
  printf '%s\n' "$list" | python3 -I -c "$COPY_TREE_PY" "$SRC" "$DEST" "$skip" "$CHECK" "$DRY" "${AODD_NO_BACKUP:-0}" || rc=$?
  case "$rc" in
    0) ;;
    3) DRIFT=1 ;;
    *) echo "error   could not copy $rel into $DEST (exit $rc)" >&2; exit 1 ;;
  esac
}

copy_module() {  # copy_module <module> <dest root>: optional/<module>/{skills,agents,rules,hooks,scripts,schedules,docs}
  local d
  for d in skills agents rules hooks scripts schedules docs; do copy_tree "$d" "$2" "$SRC/optional/$1"; done
}

# ---- --check: which installed files differ from this checkout (nothing is copied) ----------------------
if [ "$CHECK" = 1 ]; then
  check_home() {  # check_home <home>: core plus the modules that home already has
    local h="$1" d
    [ -f "$h/hooks/_aodd_paths.py" ] || return 0
    echo "check   $h"
    for d in skills agents rules hooks scripts docs; do copy_tree "$d" "$h"; done
    { [ -f "$h/skills/memory/SKILL.md" ] || [ -f "$h/skills/memory/SKILL.md" ]; } && copy_module memory "$h"
    [ -f "$h/scripts/install-schedules.py" ] && copy_module schedules "$h"
    [ -f "$h/skills/reverse-engineer-anything/SKILL.md" ] && copy_module rea "$h"
    return 0
  }
  check_home "$DEST"
  [ -n "$PROJECT_ROOT" ] || check_home "${CODEX_HOME:-$HOME/.codex}"
  AGY_CHECK="${AGY_HOME:-$HOME/.gemini/antigravity-cli}"
  if [ -z "$PROJECT_ROOT" ] && [ -f "$AGY_CHECK/hooks/_aodd_paths.py" ]; then
    echo "check   $AGY_CHECK"
    for d in skills agents rules docs; do copy_tree "$d" "$AGY_CHECK"; done
    [ -f "$AGY_CHECK/skills/reverse-engineer-anything/SKILL.md" ] && copy_module rea "$AGY_CHECK"
    copy_file "$SRC/hooks/_aodd_paths.py" "$AGY_CHECK/hooks/_aodd_paths.py"
  fi
  [ "$DRIFT" = 0 ] && echo "ok      no drift"
  exit "$DRIFT"
fi

# ---- keep an installed rea on upgrade unless --core-only was requested ---------------------------
if [ -z "$PROJECT_ROOT" ] && [ "$CHECK" = 0 ] && [ "$CORE_ONLY" = 0 ] && ! has_mod rea \
    && [ -f "$DEST/.aodd-installed-files" ] \
    && grep -qxF "skills/reverse-engineer-anything/SKILL.md" "$DEST/.aodd-installed-files" \
    && [ -f "$DEST/skills/reverse-engineer-anything/SKILL.md" ]; then
  add_mod rea
  REA_KEPT=1
  echo "note    rea: existing install found, keeping it (use --core-only to remove it)"
fi

# ---- module choice -------------------------------------------------------------------------------
ask() {  # ask <question>: y/N, default no; --yes never asks
  local r; [ "$YES" = 1 ] && return 1
  read -r -p "$1 [y/N] " r || return 1
  case "$r" in y|Y|yes|YES) return 0 ;; *) return 1 ;; esac
}
if [ "$MODS_SET" = 0 ] && [ "$YES" = 0 ] && [ -t 0 ]; then
  echo "Core installs always. Optional modules (add later with ./install.sh --with <name>):"
  ask "  memory: agents recall past decisions and lessons across sessions and projects. Install?" && add_mod memory
  ask "  schedules: weekly team review, cleanup report and backups run by themselves at times you pick. Install?" && add_mod schedules
  if [ "$REA_KEPT" = 0 ]; then
    ask "  rea: reverse-engineering skill and MCP setup for shipped binaries/packages. Install?" && add_mod rea
  fi
fi
if [ "$AGENTS_SET" = 0 ] && [ "$YES" = 0 ] && [ -t 0 ]; then
  found codex && ask "  Codex found: also install into ${CODEX_HOME:-~/.codex}?" && CODEX_ON=1
  found agy && ask "  Antigravity found: also install into it (install-agy.sh)?" && AGY_ON=1
elif [ "$AGENTS_SET" = 0 ]; then
  # not a terminal: never add a new target, but keep one that already has an aodd install up to date
  if [ -f "${CODEX_HOME:-$HOME/.codex}/hooks/_aodd_paths.py" ]; then CODEX_ON=1; echo "note    Codex: existing install found, updating it"
  else found codex && echo "note    Codex found: add --codex to install into it"; fi
  if [ -f "${AGY_HOME:-$HOME/.gemini/antigravity-cli}/hooks/_aodd_paths.py" ]; then AGY_ON=1; echo "note    Antigravity: existing install found, updating it"
  else found agy && echo "note    Antigravity found: add --agy to install into it"; fi
fi
if [ "$MODS_SET" = 0 ] && [ "$YES" = 0 ] && [ ! -t 0 ]; then
  echo "note    not a terminal: installing core only (use --with memory,schedules,rea or --all for modules)"
fi
echo "modules core${MODS:+ $MODS}"
# memory vault: optional. Asked only in a terminal without --yes, and only when the memory module is chosen.
# Empty answer = the module is installed but inert (nothing is read or written centrally). Values go to settings.json env.
if has_mod memory; then
  if [ "$YES" = 0 ] && [ "$DRY" = 0 ] && [ -t 0 ] && [ -z "${AODD_VAULT_REPO:-}" ]; then
    read -r -p "  memory vault repo folder (AODD_VAULT_REPO, empty = inert): " v || v=""
    if [ -n "$v" ]; then
      export AODD_VAULT_REPO="${v/#\~/$HOME}"
      read -r -p "  vault remote URL, for the clone hint (AODD_VAULT_REMOTE, optional): " r || r=""
      [ -n "$r" ] && export AODD_VAULT_REMOTE="$r"
      read -r -p "  folder that holds your Personal projects (AODD_PERSONAL_ROOT, optional): " pr || pr=""
      [ -n "$pr" ] && export AODD_PERSONAL_ROOT="${pr/#\~/$HOME}"
      read -r -p "  Company folders, colon-separated (AODD_COMPANY_ROOTS, optional): " cr || cr=""
      [ -n "$cr" ] && export AODD_COMPANY_ROOTS="$cr"
    fi
  fi
  if [ -n "${AODD_VAULT_REPO:-}" ]; then echo "memory  vault repo: $AODD_VAULT_REPO (active once that folder exists)"
  else echo "memory  no vault repo set (AODD_VAULT_REPO): the memory module is installed but inert"; fi
fi

# schedule times: asked in a terminal, defaults otherwise
SCHED_ARGS=()
if has_mod schedules; then
  SCHED_PY="$SRC/optional/schedules/scripts/install-schedules.py"
  if [ "$YES" = 0 ] && [ "$MODS_SET" = 0 ] && [ -t 0 ]; then
    echo "Schedule times (24h HH:MM, optionally preceded by daily|mon..sun; Enter keeps the default; 'off' skips a job):"
    while IFS=$'\t' read -r -u 3 job def what; do
      [ "$job" = memory-backup ] && ! has_mod memory && continue
      read -r -p "  $job (${what%%:*}) [$def]: " t || t=""
      SCHED_ARGS+=(--set "$job=${t:-$def}")
    done 3< <(python3 "$SRC/optional/schedules/scripts/install-schedules.py" --list)
    printf '  schedule these? [Y/n] '; read -r t || t=""
    case "$t" in n|N|no) SCHED_ARGS=(--only none) ;; esac
  fi
fi

finish_manifest() {  # finish_manifest <dest root>: prune files an earlier install of this package placed and the package no longer ships (listed in .aodd-installed-files, never user files); no old manifest = prune nothing
  local root="$1" f old="$1/.aodd-installed-files" new="$1/.aodd-installed-files.new"
  { [ "$CHECK" != 1 ] && [ "$DRY" != 1 ] && [ -f "$new" ]; } || return 0
  sort -u "$new" -o "$new"
  if [ -f "$old" ]; then
    while IFS= read -r f; do
      case "$f" in ""|/*|*..*) continue ;; esac
      grep -qxF -- "$f" "$new" && continue
      if [ -f "$root/$f" ]; then
        echo "PRUNE   $root/$f (no longer shipped)"
        rm -f "$root/$f"; rmdir -p "$(dirname "$root/$f")" 2>/dev/null || true
      fi
    done < "$old"
  fi
  mv "$new" "$old"
}

# Retire only the explicitly obsolete contracts, preserving the previous contents.
DEST="$DEST" DRY="$DRY" INHERIT_WORKFLOW="$INHERIT_WORKFLOW" python3 - <<'PYRETIRE'
import os
from pathlib import Path
home = Path(os.environ["DEST"])
paths = [home / "rules/aodd.md"]
if os.environ["INHERIT_WORKFLOW"] == "1":
    paths.append(home / "rules/ai-sdlc-workflow.md")
for path in paths:
    if not path.is_file():
        continue
    backup = path.with_name(path.name + ".aodd-bak")
    i = 1
    while backup.exists():
        backup = path.with_name(path.name + f".aodd-bak.{i}")
        i += 1
    print(f"RETIRE  {path} -> {backup}")
    if os.environ["DRY"] != "1":
        path.rename(backup)
PYRETIRE
for d in skills agents rules hooks scripts docs; do copy_tree "$d"; done
for m in $MODS; do copy_module "$m" "$DEST"; done
finish_manifest "$DEST"
RUST_HOOKS_ON=0
RUST_BIN="$SRC/hooks-rs/target/release/aodd-hooks"
if [ -f "$SRC/hooks-rs/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
  if [ "$DRY" = 1 ]; then echo "BUILD   $RUST_BIN (would build)"; else cargo build --release --manifest-path "$SRC/hooks-rs/Cargo.toml"; fi
elif [ ! -x "$RUST_BIN" ]; then  # no cargo: the prebuilt binary of this VERSION, checked by SHA-256
  if [ "$DRY" = 1 ]; then echo "FETCH   $RUST_BIN (would download the prebuilt binary)"
  elif ! "$SRC/scripts/fetch-hooks-binary.sh" "$SRC" "$RUST_BIN"; then echo "warn    no aodd-hooks binary (cargo missing, prebuilt download failed): hooks run without it"; fi
fi
if [ "$DRY" = 1 ] || [ -x "$RUST_BIN" ]; then RUST_HOOKS_ON=1; fi
if [ "$RUST_HOOKS_ON" = 1 ] && [ "$DRY" != 1 ]; then copy_file "$RUST_BIN" "$DEST/hooks/aodd-hooks"; fi

# Register hooks in settings.json / hooks.json (python3 stdlib; refuses to touch an unparsable file)
register_hooks() {  # register_hooks <dest> <settings file name> [write env: 1]
DRY="$DRY" DEST="$1" HFILE="$2" WRITE_ENV="${3:-0}" MODS="$MODS" RUST_HOOKS_ON="$RUST_HOOKS_ON" python3 - <<'PY'
import json, os, shlex, sys
from pathlib import Path

dest = Path(os.environ["DEST"])
dry = os.environ["DRY"] == "1"
settings = dest / os.environ["HFILE"]
mods = os.environ["MODS"].split()


PROJECT = os.environ.get("AODD_PROJECT_ROOT", "")
RUST_ON = os.environ.get("RUST_HOOKS_ON") == "1"
RUST_HOOKS = {
    "auditor-readonly.py", "secret-read-guard.py", "coding-rules-gate.py",
    "dirty-branch-switch-guard.py", "code-search-guard.py", "skill-capture-nudge.py",
    "done-gate.py", "work-log.py", "delegation-nudge.py", "subagent-rules.py",
    "agent-memory-guard.py", "unified-memory-guard.py",  # now in `dispatch PreToolUse` (inert without the vault layout); old name kept for cleanup
}
MEMORY_PY = {"memory-recall.py", "memory-write-scan.py", "session-start-recent.py", "project-memory.py"}  # memory, retired when chosen


VAULT_VARS = ("AODD_VAULT_REPO", "AODD_VAULT_REMOTE", "AODD_PERSONAL_ROOT", "AODD_COMPANY_ROOTS")


# Hooks fail open when the binary is missing (a broken install must not block work), so the Stop hook
# (registered in every install) says so once per turn; the per-tool hooks stay silent.
MISSING_WARN = ("{ printf '%s\\n' '{\"systemMessage\":\"aodd-hooks binary is missing: AODD guards are off. "
                "Re-run the aodd-aisdlc install.sh.\"}'; exit 0; }")


def cmd(script, *args):  # every registered hook is an `aodd-hooks` subcommand (see the binary check above)
    tail = f" {' '.join(args)}" if args else ""
    missing = MISSING_WARN if args == ("dispatch", "Stop") else "exit 0"
    if PROJECT:
        return f'f="$CLAUDE_PROJECT_DIR/.claude/hooks/aodd-hooks"; [ -x "$f" ] || {missing}; CLAUDE_HOME="$CLAUDE_PROJECT_DIR/.claude" exec "$f"{tail}'
    f = dest / "hooks" / "aodd-hooks"
    prefix = " ".join(f"{k}={shlex.quote(os.environ[k])}" for k in VAULT_VARS if os.environ.get(k)) if os.environ["WRITE_ENV"] == "0" else ""
    exec_prefix = f"{prefix} " if prefix else ""
    return f'f="{f}"; [ -x "$f" ] || {missing}; {exec_prefix}exec "$f"{tail}'


DISPATCH_CORE = [
    ("PreToolUse", "*", "aodd-hooks", ("dispatch", "PreToolUse")),
    ("PostToolUse", "*", "aodd-hooks", ("dispatch", "PostToolUse")),
    ("Stop", "*", "aodd-hooks", ("dispatch", "Stop")),
]
MODULE = {  # memory: the aodd-hooks memory subcommands
    "memory": [
        ("UserPromptSubmit", "*", "aodd-hooks", ("memory", "recall")),
        ("PreToolUse", "Write|Edit", "aodd-hooks", ("memory", "write-scan")),
        ("SessionStart", "startup|resume|clear", "aodd-hooks", ("memory", "session-start")),
        ("SessionStart", "*", "aodd-hooks", ("dispatch", "SessionStart")),  # project-memory start (vault layout only)
    ],
}
CLAUDE_ONLY = [("SubagentStart", "*", "aodd-hooks", ("dispatch", "SubagentStart"))]
if RUST_ON:
    WANT = DISPATCH_CORE + (CLAUDE_ONLY if settings.name == "settings.json" else []) + [w for m in mods for w in MODULE.get(m, [])]
else:
    WANT = []
    print(f"warn    no aodd-hooks binary (install cargo): no hooks registered in {settings.name}")

try:
    data = json.loads(settings.read_text()) if settings.is_file() else {}
except json.JSONDecodeError as e:
    sys.exit(f"{settings.name} is not valid JSON ({e}); fix it and re-run. Hooks NOT registered.")
if not isinstance(data, dict):
    sys.exit(f"{settings.name} is not a JSON object; hooks NOT registered.")


def registered_args(c, script):
    """The arguments a registered command passes to `script`, or None if it is not that script."""
    if script == "aodd-hooks":  # `exec "$f" <args>`: dispatch <event>, or memory <name>
        if "aodd-hooks" not in c or 'exec "$f" ' not in c:
            return None
        rest = c.rstrip().split('exec "$f" ', 1)[1]
        return tuple(rest.replace('"', " ").split())
    sub = script[:-3]
    if "aodd-hooks" in c and f" {sub}" in c and " dispatch " not in c:
        rest = c.rstrip().split(f" {sub}", 1)[1]
        return tuple(rest.replace('"', " ").split())
    if script not in c:
        return None
    rest = c.rstrip().rsplit('"$f"', 1)[1] if '"$f"' in c else c.rsplit(script, 1)[1]
    return tuple(rest.replace('"', " ").split())


global_hooks = {}
if PROJECT:
    global_settings = Path(os.environ["AODD_GLOBAL_HOME"]) / "settings.json"
    try:
        global_hooks = json.loads(global_settings.read_text()).get("hooks", {})
    except (OSError, ValueError):
        pass  # A missing or invalid global config cannot replace working project hooks.
hooks = data.setdefault("hooks", {})
changed = 0
if RUST_ON:  # retire individual hook registrations now handled by `aodd-hooks dispatch <event>` / `memory <name>`
    retired = RUST_HOOKS | (MEMORY_PY if "memory" in mods else set())
    for event in ("PreToolUse", "PostToolUse", "Stop", "SubagentStart", "UserPromptSubmit", "SessionStart"):
        groups = hooks.get(event, [])
        for group in groups:
            old = group.get("hooks", [])
            group["hooks"] = [h for h in old if not any(registered_args(h.get("command", ""), s) is not None for s in retired)]
            changed += len(old) - len(group["hooks"])
        if groups:
            hooks[event] = [g for g in groups if g.get("hooks")]
for event, matcher, script, args in WANT:
    groups = hooks.setdefault(event, [])
    label = f"{script} {' '.join(args)}".strip()
    inherited = (Path(os.environ["AODD_GLOBAL_HOME"]) / "hooks" / script).is_file() and any(
        registered_args(h.get("command", ""), script) == args
        for g in global_hooks.get(event, []) for h in g.get("hooks", []))
    if PROJECT and inherited:
        for group in groups:
            old = group.get("hooks", [])
            group["hooks"] = [h for h in old if registered_args(h.get("command", ""), script) != args]
            changed += len(old) - len(group["hooks"])
        hooks[event] = [g for g in groups if g.get("hooks")]
        print(f"hook    {event:<16} {label}: inherited global registration")
        continue
    mine = [h for g in groups for h in g.get("hooks", []) if registered_args(h.get("command", ""), script) == args]
    if mine:
        old = [h for h in mine if h.get("command") != cmd(script, *args)]
        for h in old:
            h["command"] = cmd(script, *args)
        changed += bool(old)
        print(f"hook    {event:<16} {label}: " + (f"upgraded ({'would write' if dry else 'written'})" if old else "already registered"))
        continue
    groups.append({"matcher": matcher, "hooks": [{"type": "command", "command": cmd(script, *args)}]})
    changed += 1
    print(f"hook    {event:<16} {label}: {'would register' if dry else 'registered'}")

# AODD_* paths: written only for variables the user has set; an existing different value is kept
if os.environ["WRITE_ENV"] == "1":
    PATHVARS = ("AODD_HOME", "AODD_REPORTS", "AODD_STATE", "AODD_PLANS", "AODD_WORKLOG", "AODD_MEMORY",
                "AODD_VAULT_REPO", "AODD_VAULT_REMOTE", "AODD_PERSONAL_ROOT", "AODD_COMPANY_ROOTS",
                "AODD_WORKSPACE", "AODD_WORKLOG_SKIP", "AODD_REPOS", "AODD_RECALL_EXTRA", "AODD_DIGEST",
                "AODD_PROJECT_ALIASES", "AODD_REPORT_KINDS", "AODD_AGY_TRANSCRIPTS")
    want = {k: os.environ[k] for k in PATHVARS if os.environ.get(k)}
    env = data.setdefault("env", {}) if want else {}
    for k, v in sorted(want.items()):
        if env.get(k) == v:
            continue
        if k in env:
            print(f"env     {k}: kept {env[k]!r} (you have {v!r} in your shell; edit {settings.name} to change)")
            continue
        env[k] = v
        changed += 1
        print(f"env     {k}={v}: {'would write' if dry else 'written'}")

# Claude Code loads every .md under rules/ at session start; only the workflow file should. Exclude the rest (settings.json only).
# Preserve all user excludes, including an explicit workflow exclusion used by conditional routers.
# rules/robot/ and rules/gemini-prompting.md were removed from the package; old copies stay excluded.
if settings.name == "settings.json":
    EXCLUDES = ["**/rules/ai-sdlc/**", "**/rules/effort/**", "**/rules/coding/**", "**/rules/playwright/**", "**/rules/robot/**",
                "**/rules/product-design.md", "**/rules/gui-fixes.md", "**/rules/data-testid-mapping.md", "**/rules/gemini-prompting.md", "**/rules/compact.md"]
    cur = data.get("claudeMdExcludes", [])
    if isinstance(cur, list):
        new = list(cur)
        new += [e for e in EXCLUDES if e not in new]
        if new != cur:
            data["claudeMdExcludes"] = new
            changed += 1
            print(f"exclude claudeMdExcludes: {'would write' if dry else 'written'} ({len(new)} entries)")
    else:
        print("exclude claudeMdExcludes is not a list: kept as is")

if changed and not dry:
    if settings.is_file():
        bak = settings.with_name(settings.name + ".aodd-bak")
        if not bak.exists() and os.environ.get("AODD_NO_BACKUP") != "1":
            bak.write_text(settings.read_text())
            print(f"backup  {bak}")
    settings.parent.mkdir(parents=True, exist_ok=True)
    settings.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
PY
}
write_aodd_block() {  # write_aodd_block <AGENTS.md> [header line] [pointer: 1]: the aodd block between markers (the contract inlined, or with pointer=1 only a pointer to it); a re-run replaces it in place
  local AG="$1" HEAD="${2:-}" POINTER="${3:-0}" BLOCK BODY
  if [ "$POINTER" = 1 ]; then  # project mode: .claude/rules/ai-sdlc-workflow.md is already auto-loaded, so inlining it too would load it twice
    BODY="$(printf 'AODD / ai-sdlc contract: `.claude/rules/ai-sdlc-workflow.md` (Claude Code loads it automatically).\nOther agents: read that file before any file change.')"
  else
    BODY="$(cat "$SRC/rules/ai-sdlc-workflow.md")"
  fi
  BLOCK="$(printf '<!-- aodd:begin -->\n'; [ -n "$HEAD" ] && printf '%s\n\n' "$HEAD"; printf '%s\n' "$BODY"; printf '\n<!-- aodd:end -->\n')"
  if [ "$DRY" = 1 ]; then echo "AGENTS  $AG <- aodd block (would write)"; return 0; fi
  mkdir -p "$(dirname "$AG")"
  [ "${AODD_NO_BACKUP:-0}" != 1 ] && [ -f "$AG" ] && [ ! -e "$AG.aodd-bak" ] && ! grep -q "aodd:begin" "$AG" && cp "$AG" "$AG.aodd-bak" && echo "backup  $AG.aodd-bak"
  AG="$AG" BLOCK="$BLOCK" python3 - <<'PY'
import os, re
from pathlib import Path
f, block = Path(os.environ["AG"]), os.environ["BLOCK"].rstrip("\n") + "\n"
old = f.read_text() if f.is_file() else ""
pat = re.compile(r"<!-- aodd:begin -->.*?<!-- aodd:end -->\n?", re.S)
new = pat.sub(lambda _: block, old) if pat.search(old) else (old + ("\n" if old and not old.endswith("\n\n") else "") + block)
if new != old:
    f.write_text(new)
    print(f"AGENTS  {f} <- aodd block")
else:
    print(f"AGENTS  {f}: aodd block up to date")
PY
}

register_hooks "$DEST" settings.json "$([ -n "$PROJECT_ROOT" ] && echo 0 || echo 1)"

IMPORT='@rules/ai-sdlc-workflow.md'; OLD_IMPORT='@rules/aodd.md'
if [ -n "$PROJECT_ROOT" ]; then :
elif [ "$CLAUDE_MD" = 1 ]; then
  if [ -f "$DEST/CLAUDE.md" ] && grep -qxF "$OLD_IMPORT" "$DEST/CLAUDE.md"; then  # upgrade: swap the old import in place, no duplicate line
    echo "REPLACE $DEST/CLAUDE.md: $OLD_IMPORT -> $IMPORT"
    [ "$DRY" = 1 ] || DEST="$DEST" OLD="$OLD_IMPORT" NEW="$IMPORT" python3 - <<'PY'
import os
from pathlib import Path
f = Path(os.environ["DEST"]) / "CLAUDE.md"
out, seen = [], False
for l in f.read_text().split("\n"):
    if l in (os.environ["OLD"], os.environ["NEW"]):
        if seen:
            continue
        l, seen = os.environ["NEW"], True
    out.append(l)
f.write_text("\n".join(out))
PY
  elif [ -f "$DEST/CLAUDE.md" ] && grep -qxF "@AGENTS.md" "$DEST/CLAUDE.md" && [ -f "$DEST/AGENTS.md" ] && grep -qF "ai-sdlc-workflow.md" "$DEST/AGENTS.md"; then
    echo "CLAUDE.md routes through AGENTS.md"
  elif [ -f "$DEST/CLAUDE.md" ] && grep -qxF "$IMPORT" "$DEST/CLAUDE.md"; then
    echo "CLAUDE.md already imports $IMPORT"
  elif [ -f "$DEST/settings.json" ] && python3 -c "import json,sys; ex=json.load(open(sys.argv[1])).get('claudeMdExcludes',[]); sys.exit(0 if any('ai-sdlc-workflow.md' in str(x) for x in ex) else 1)" "$DEST/settings.json" 2>/dev/null; then
    echo "CLAUDE.md skips $IMPORT (excluded in settings.json)"
  else
    echo "APPEND  $DEST/CLAUDE.md <- $IMPORT"
    [ "$DRY" = 1 ] || { mkdir -p "$DEST"; printf '\n%s\n' "$IMPORT" >> "$DEST/CLAUDE.md"; }
  fi
else
  echo "next    add the line '$IMPORT' to $DEST/CLAUDE.md (or re-run with --claude-md) so the AODD contract loads every session"
fi
if [ "$CODEX_ON" = 1 ]; then
  CDEST="${CODEX_HOME:-$HOME/.codex}"
  echo "install into: $CDEST (codex)"
  # Ship all skill entries and their references. AGENTS.md points to rules by path.
  for d in skills agents rules hooks scripts docs; do copy_tree "$d" "$CDEST"; done
  for m in $MODS; do copy_module "$m" "$CDEST"; done
  finish_manifest "$CDEST"
  if [ "$RUST_HOOKS_ON" = 1 ] && [ "$DRY" != 1 ]; then
    copy_file "$RUST_BIN" "$CDEST/hooks/aodd-hooks"
  fi
  register_hooks "$CDEST" hooks.json
  write_aodd_block "$CDEST/AGENTS.md" "> The rules/, docs/ and skills/ paths named below live under $CDEST; read rules/ai-sdlc/*.md there when the contract says so."
fi
if [ -n "$PROJECT_ROOT" ]; then
  # Claude Code loads .claude/rules/ itself; AGENTS.md points other readers (Codex, Antigravity) at that file instead of repeating it
  if [ "$INHERIT_WORKFLOW" = 1 ]; then
    if [ "$DRY" = 1 ]; then echo "AGENTS  $PROJECT_ROOT/AGENTS.md: would retire duplicate AODD block"
    else
      PROJECT_ROOT="$PROJECT_ROOT" python3 - <<'PYBLOCK'
import os, re
from pathlib import Path
p = Path(os.environ["PROJECT_ROOT"]) / "AGENTS.md"
if p.is_file():
    old = p.read_text()
    new = re.sub(r"<!-- aodd:begin -->.*?<!-- aodd:end -->\n?", "", old, flags=re.S)
    if new != old:
        p.write_text(new)
PYBLOCK
    fi
  else
  write_aodd_block "$PROJECT_ROOT/AGENTS.md" "> Managed by aodd-aisdlc (install.sh --project). The rules/, skills/, hooks/, scripts/, agents/ and docs/ paths here live under this repo's .claude/ folder (~/.claude means the same)." 1
  fi
  CM="$PROJECT_ROOT/CLAUDE.md"   # Claude Code reads CLAUDE.md, so it imports the AGENTS.md contract too
  if [ -f "$CM" ] && grep -qxF '@AGENTS.md' "$CM"; then :
  elif [ "$DRY" = 1 ]; then echo "CLAUDE  $CM <- @AGENTS.md (would add)"
  else
    [ -s "$CM" ] && [ -n "$(tail -c1 "$CM")" ] && printf '\n' >> "$CM"
    printf '@AGENTS.md\n' >> "$CM"; echo "CLAUDE  $CM <- @AGENTS.md"
  fi
  GI="$PROJECT_ROOT/.gitignore"   # Python writes __pycache__ beside the hooks it imports
  if [ -f "$GI" ] && grep -qxF '__pycache__/' "$GI"; then :
  elif [ "$DRY" = 1 ]; then echo "gitignore $GI <- __pycache__/ (would add)"
  else
    [ -s "$GI" ] && [ -n "$(tail -c1 "$GI")" ] && printf '\n' >> "$GI"
    printf '__pycache__/\n' >> "$GI"; echo "gitignore $GI <- __pycache__/"
  fi
fi
if has_mod schedules; then
  # real install runs the copy in the destination; a dry run (or AODD_SCHEDULES_DRY_RUN=1, for tests) only previews
  SP="$DEST/scripts/install-schedules.py"; SDRY=()
  if [ "$DRY" = 1 ] || [ "${AODD_SCHEDULES_DRY_RUN:-0}" = 1 ]; then SP="$SRC/optional/schedules/scripts/install-schedules.py"; SDRY=(--dry-run); fi
  python3 "$SP" ${SDRY[@]+"${SDRY[@]}"} --modules "${MODS// /,}" ${SCHED_ARGS[@]+"${SCHED_ARGS[@]}"} || echo "warn    schedules were not installed (see above); re-run ./install.sh --with schedules"
fi
if has_mod rea && [ -z "$PROJECT_ROOT" ]; then  # optional module: REA's own `rea setup` registers its MCP server (and skill) per client; AODD_REA_CMD replaces the launcher (tests)
  if [ -n "${AODD_REA_CMD:-}" ]; then read -r -a REA <<<"$AODD_REA_CMD"
  elif command -v rea >/dev/null 2>&1; then REA=(rea)
  elif command -v npx >/dev/null 2>&1; then REA=(npx -y rea-agents@6.8.0)
  else REA=(); echo "warn    rea: neither rea nor npx found; install Node, then re-run ./install.sh"; fi
  if [ ${#REA[@]} -gt 0 ]; then
    RCLIENTS="claude_code"; [ "$CODEX_ON" = 1 ] && RCLIENTS="$RCLIENTS codex"; [ "$AGY_ON" = 1 ] && RCLIENTS="$RCLIENTS antigravity"
    if [ "$DRY" = 1 ]; then RMODE=--dry-run; else RMODE=--yes; fi
    for c in $RCLIENTS; do
      echo "rea     setup --client $c $RMODE"
      "${REA[@]}" setup --client "$c" "$RMODE" || echo "warn    rea setup for $c failed (see above); check with: rea doctor --client $c"
    done
  fi
fi
if [ "$AGY_ON" = 1 ]; then  # Antigravity: its own installer (skills, agents, AGENTS.md block, agy hooks)
  AGY_ARGS=()
  [ "$DRY" = 1 ] && AGY_ARGS+=(--dry-run)
  has_mod rea && AGY_ARGS+=(--with-rea)
  bash "$SRC/install-agy.sh" ${AGY_ARGS[@]+"${AGY_ARGS[@]}"}
fi
echo "state   reports, plans and hook state live under \${AODD_HOME:-~/.aodd} (override: AODD_REPORTS, AODD_STATE, AODD_PLANS, AODD_WORKLOG, AODD_MEMORY; see README)"
if [ -n "$PROJECT_ROOT" ]; then echo "review  git -C $PROJECT_ROOT status && git -C $PROJECT_ROOT diff   (nothing was committed)"; fi
echo "done"
