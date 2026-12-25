#!/usr/bin/env bash
# Install aodd-aisdlc into an Antigravity environment (default ~/.gemini/antigravity-cli, override with AGY_HOME).
#   ./install-agy.sh [--dry-run] [--no-backup]
# Copies skills, agents and rules, and writes AODD rules into the Antigravity instruction file
# (AGENTS.md) between <!-- aodd:begin --> and <!-- aodd:end --> markers; registers `aodd-hooks agy <start|pre|post|stop>`
# in Antigravity's config/hooks.json (additive, idempotent, fail-open; needs the binary).
# An existing file that differs is printed as UPDATE and its old content is kept next to it as <file>.aodd-bak
# (--no-backup or AODD_NO_BACKUP=1: no .aodd-bak files at all).
# Prunes only files an earlier run placed (listed in $AGY_HOME/.aodd-installed-files) that the package no longer ships;
# never a user's file. Never chmods files it did not install.
set -euo pipefail

DRY=0
for a in "$@"; do
  case "$a" in
    --dry-run) DRY=1 ;;
    --no-backup) export AODD_NO_BACKUP=1 ;;
    -h|--help) sed -n '2,11p' "$0"; exit 0 ;;
    *) echo "unknown option: $a" >&2; exit 2 ;;
  esac
done

SRC="$(cd "$(dirname "$0")" && pwd)"
AGY_HOME="${AGY_HOME:-$HOME/.gemini/antigravity-cli}"

if [ -n "${GEMINI_HOME:-}" ]; then
  GEMINI_DIR="$GEMINI_HOME"
elif [ -f "$AGY_HOME/AGENTS.md" ] || [ -f "$AGY_HOME/GEMINI.md" ] || [ -f "$AGY_HOME/config/hooks.json" ]; then
  GEMINI_DIR="$AGY_HOME"
elif [ "$(basename "$AGY_HOME")" = "antigravity-cli" ]; then
  GEMINI_DIR="$(dirname "$AGY_HOME")"
elif [ -f "$(dirname "$AGY_HOME")/AGENTS.md" ] || [ -f "$(dirname "$AGY_HOME")/GEMINI.md" ] || [ -f "$(dirname "$AGY_HOME")/config/hooks.json" ]; then
  GEMINI_DIR="$(dirname "$AGY_HOME")"
else
  GEMINI_DIR="$(dirname "$AGY_HOME")"
fi

if [ -f "$GEMINI_DIR/GEMINI.md" ] && [ ! -f "$GEMINI_DIR/AGENTS.md" ]; then
  AG="$GEMINI_DIR/GEMINI.md"
else
  AG="$GEMINI_DIR/AGENTS.md"
fi

HFILE="$GEMINI_DIR/config/hooks.json"

[ "$DRY" = 1 ] && echo "[dry-run] nothing will be written"
echo "install into: $AGY_HOME (agy)"
echo "instruction file: $AG"
echo "hooks config: $HFILE"

copy_file() {  # copy_file <src> <dest>
  local s="$1" d="$2"
  if [ -e "$d" ]; then
    if cmp -s "$s" "$d"; then return 0; fi
    if [ "${AODD_NO_BACKUP:-0}" = 1 ]; then echo "UPDATE  $d"; else
      echo "UPDATE  $d (old content kept as $d.aodd-bak)"
      [ "$DRY" = 1 ] || { [ -e "$d.aodd-bak" ] || cp "$d" "$d.aodd-bak"; }
    fi
  else
    echo "NEW     $d"
  fi
  [ "$DRY" = 1 ] || { mkdir -p "$(dirname "$d")"; cp "$s" "$d"; if [ -x "$s" ]; then chmod +x "$d"; fi; }
}

MANIFEST="$AGY_HOME/.aodd-installed-files"
[ "$DRY" = 1 ] || { mkdir -p "$AGY_HOME"; : > "$MANIFEST.new"; }
record() { [ "$DRY" = 1 ] || printf '%s\n' "$1" >> "$MANIFEST.new"; }  # record <path under AGY_HOME>

copy_tree() {  # copy_tree <relative dir> [dest root]: every file except tests and caches
  local rel="$1" f DEST="${2:-$AGY_HOME}"
  [ -d "$SRC/$rel" ] || return 0
  while IFS= read -r f; do
    copy_file "$SRC/$f" "$DEST/$f"
    record "$f"
  done < <(cd "$SRC" && find "$rel" -type f ! -name 'test_*.py' ! -name '*.pyc' ! -path '*/__pycache__/*' ! -path '*/git-hooks/*' | sort)
}

# Ship all standalone skills and their references. AGENTS.md points to rules and docs by path.
for d in skills agents rules docs; do copy_tree "$d"; done
copy_file "$SRC/hooks/_aodd_paths.py" "$AGY_HOME/hooks/_aodd_paths.py"  # standalone skills resolve plans without Claude
copy_file "$SRC/scripts/check_html.py" "$AGY_HOME/scripts/check_html.py"  # the HTML check in phase1-interview.md
record hooks/_aodd_paths.py; record scripts/check_html.py

if [ "$DRY" != 1 ]; then  # same rules as finish_manifest in install.sh; no old manifest = prune nothing
  sort -u "$MANIFEST.new" -o "$MANIFEST.new"
  if [ -f "$MANIFEST" ]; then
    while IFS= read -r f; do
      case "$f" in ""|/*|*..*) continue ;; esac
      grep -qxF -- "$f" "$MANIFEST.new" && continue
      if [ -f "$AGY_HOME/$f" ]; then
        echo "PRUNE   $AGY_HOME/$f (no longer shipped)"
        rm -f "$AGY_HOME/$f"; (cd "$AGY_HOME" && rmdir -p "$(dirname "$f")" 2>/dev/null) || true
      fi
    done < "$MANIFEST"
  fi
  mv "$MANIFEST.new" "$MANIFEST"
fi

# Hook binary: the Rust `aodd-hooks` (built here when cargo is present). Without it no agy hook is registered.
RUST_BIN="$SRC/hooks-rs/target/release/aodd-hooks"
if [ -f "$SRC/hooks-rs/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
  if [ "$DRY" = 1 ]; then echo "BUILD   $RUST_BIN (would build)"; else cargo build --release --manifest-path "$SRC/hooks-rs/Cargo.toml" >&2 || true; fi
elif [ ! -x "$RUST_BIN" ]; then  # no cargo: the prebuilt binary of this VERSION, checked by SHA-256
  if [ "$DRY" = 1 ]; then echo "FETCH   $RUST_BIN (would download the prebuilt binary)"
  elif ! "$SRC/scripts/fetch-hooks-binary.sh" "$SRC" "$RUST_BIN" >&2; then echo "warn    no aodd-hooks binary (cargo missing, prebuilt download failed): agy hooks not registered"; fi
fi
if [ -x "$RUST_BIN" ]; then copy_file "$RUST_BIN" "$AGY_HOME/hooks/aodd-hooks"; fi

# Instruction file (AGENTS.md / GEMINI.md)
BLOCK="$(printf '<!-- aodd:begin -->\n> The rules/, docs/ and skills/ paths named below live under %s; read rules/ai-sdlc/*.md there when the contract says so.\n\n' "$AGY_HOME"; cat "$SRC/rules/ai-sdlc-workflow.md"; printf '\n<!-- aodd:end -->\n')"
if [ "$DRY" = 1 ]; then
  echo "AGENTS  $AG <- aodd block (would write)"
else
  mkdir -p "$GEMINI_DIR"
  AG="$AG" BLOCK="$BLOCK" python3 - <<'PY'
import os, re
from pathlib import Path

f, block = Path(os.environ["AG"]), os.environ["BLOCK"].rstrip("\n") + "\n"
old = f.read_text() if f.is_file() else ""
pat = re.compile(r"<!-- aodd:begin -->.*?<!-- aodd:end -->\n?", re.S)
new = pat.sub(lambda _: block, old) if pat.search(old) else (old + ("\n" if old and not old.endswith("\n\n") else "") + block)
if new != old:
    bak = f.with_name(f.name + ".aodd-bak")
    if old and not bak.exists() and os.environ.get("AODD_NO_BACKUP") != "1":  # back up the user's file once, only when we are about to change it
        bak.write_text(old)
        print(f"backup  {bak}")
    f.write_text(new)
    print(f"AGENTS  {f} <- aodd block")
else:
    print(f"AGENTS  {f}: aodd block up to date")
PY
fi

# Retire only the AODD-managed block in the alternate global context file.
ALT="$GEMINI_DIR/GEMINI.md"
if [ "$AG" != "$ALT" ] && [ -f "$ALT" ]; then
  if [ "$DRY" = 1 ]; then
    echo "AGENTS  $ALT: would retire duplicate AODD block"
  else
    ALT="$ALT" python3 - <<'PYALT'
import os, re
from pathlib import Path
p = Path(os.environ["ALT"])
old = p.read_text()
new = re.sub(r"<!-- aodd:begin -->.*?<!-- aodd:end -->\n?", "", old, flags=re.S)
if new != old:
    backup = p.with_name(p.name + ".aodd-bak")
    if not backup.exists() and os.environ.get("AODD_NO_BACKUP") != "1":
        backup.write_text(old)
    p.write_text(new)
    print(f"AGENTS  {p}: retired duplicate AODD block")
PYALT
  fi
fi

# Hooks config (config/hooks.json)
HOOK_BIN=""; [ -x "$RUST_BIN" ] && HOOK_BIN="$AGY_HOME/hooks/aodd-hooks"
register_hooks() {
  if [ -z "$HOOK_BIN" ] && [ "$DRY" != 1 ]; then echo "warn    no aodd-hooks binary (install cargo): agy hooks not registered in $HFILE"; return 0; fi
  HOOK_BIN="$HOOK_BIN" DRY="$DRY" HFILE="$HFILE" python3 - <<'PY'
import json, os, shlex, sys
from pathlib import Path

hfile = Path(os.environ["HFILE"])
dry = os.environ["DRY"] == "1"
hook_bin = os.environ.get("HOOK_BIN", "") or "aodd-hooks"


VAULT_VARS = ("AODD_VAULT_REPO", "AODD_VAULT_REMOTE", "AODD_PERSONAL_ROOT", "AODD_COMPANY_ROOTS")


def cmd(event):  # the Rust binary: `aodd-hooks agy <start|pre|post|stop>`
    q = f'"{hook_bin}"' if " " in hook_bin else hook_bin
    prefix = " ".join(f"{k}={shlex.quote(os.environ[k])}" for k in VAULT_VARS if os.environ.get(k))
    exec_part = f"{prefix} exec {q}" if prefix else q
    return f"{exec_part} agy {event}"


want_block = {
    "SessionStart": [
        {
            "type": "command",
            "command": cmd("start"),
            "timeout": 10
        }
    ],
    "PreToolUse": [
        {
            "matcher": "run_command|view_file|read_file|write_to_file|write_file|replace_file_content|multi_replace_file_content|edit_file|grep_search",
            "hooks": [
                {
                    "type": "command",
                    "command": cmd("pre"),
                    "timeout": 10
                }
            ]
        }
    ],
    "PostToolUse": [
        {
            "matcher": "run_command|view_file|read_file|grep_search",
            "hooks": [
                {
                    "type": "command",
                    "command": cmd("post"),
                    "timeout": 10
                }
            ]
        }
    ],
    "Stop": [
        {
            "type": "command",
            "command": cmd("stop"),
            "timeout": 10
        }
    ]
}

try:
    data = json.loads(hfile.read_text()) if hfile.is_file() else {}
except json.JSONDecodeError as e:
    sys.exit(f"{hfile.name} is not valid JSON ({e}); fix it and re-run. Hooks NOT registered.")
if not isinstance(data, dict):
    sys.exit(f"{hfile.name} is not a JSON object; hooks NOT registered.")

current = data.get("aodd-guardrails")
if current == want_block:
    print(f"hook    aodd-guardrails: already registered in {hfile}")
else:
    print(f"hook    SessionStart {cmd('start')}: {'would register' if dry else 'registered'}")
    print(f"hook    PreToolUse   {cmd('pre')}: {'would register' if dry else 'registered'}")
    print(f"hook    PostToolUse  {cmd('post')}: {'would register' if dry else 'registered'}")
    print(f"hook    Stop         {cmd('stop')}: {'would register' if dry else 'registered'}")
    if not dry:
        if hfile.is_file():
            bak = hfile.with_name(hfile.name + ".aodd-bak")
            if not bak.exists() and os.environ.get("AODD_NO_BACKUP") != "1":
                bak.write_text(hfile.read_text())
                print(f"backup  {bak}")
        hfile.parent.mkdir(parents=True, exist_ok=True)
        data["aodd-guardrails"] = want_block
        hfile.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
PY
}
register_hooks

echo "state   reports, plans and hook state live under \${AODD_HOME:-~/.aodd} (override: AODD_REPORTS, AODD_STATE, AODD_PLANS)"
echo "done"
