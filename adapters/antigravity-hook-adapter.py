#!/usr/bin/env python3
"""Antigravity Lifecycle Hook Adapter.

Bridges Antigravity's lifecycle events (PreToolUse, PostToolUse, Stop) to
AODD's hardened guardrails and gates via the `aodd-hooks` binary.

Usage:
  python3 adapters/antigravity-hook-adapter.py pre
  python3 adapters/antigravity-hook-adapter.py post
  python3 adapters/antigravity-hook-adapter.py stop
"""
import json
import os
import subprocess

for _k, _v in list(os.environ.items()):  # settings "env" values arrive unexpanded (see hooks/_aodd_paths.py)
    if _k.startswith("AODD_") or _k == "CLAUDE_HOME":
        os.environ[_k] = os.path.expanduser(os.path.expandvars(_v))
import re
import sys
from pathlib import Path


def get_hooks_dir() -> Path:
    if os.environ.get("AODD_HOOKS_DIR"):
        return Path(os.environ["AODD_HOOKS_DIR"]).expanduser()
    if os.environ.get("CLAUDE_HOME"):
        return Path(os.environ["CLAUDE_HOME"]).expanduser() / "hooks"
    return Path.home() / ".claude" / "hooks"


def get_hooks_bin() -> Path | None:
    hdir = get_hooks_dir()
    cand = hdir / "aodd-hooks"
    if cand.is_file() and os.access(cand, os.X_OK):
        return cand
    # Repo-checkout fallback when AODD_HOOKS_DIR points to `<repo>/hooks`
    repo_bin = hdir.parent / "hooks-rs" / "target" / "release" / "aodd-hooks"
    if hdir.name == "hooks" and repo_bin.is_file() and os.access(repo_bin, os.X_OK):
        return repo_bin
    return None


def _run_hook(subcmd: str, payload: dict, *args: str) -> dict | None:
    exe = get_hooks_bin()
    if not exe:
        return None
    try:
        res = subprocess.run(
            [str(exe), subcmd, *args],
            input=json.dumps(payload),
            capture_output=True,
            text=True,
            timeout=15,
        )
        out = res.stdout.strip()
        return json.loads(out) if out else None
    except Exception:
        return None


def to_claude_payload(agy_data: dict) -> dict:
    """Translate Antigravity's JSON contract to Claude Code hook payload format."""
    tool_call = agy_data.get("toolCall") or {}
    name = tool_call.get("name", "")
    args = tool_call.get("args") or {}
    tool_name = name or agy_data.get("tool_name", "")
    tool_input = dict(args) if args else dict(agy_data.get("tool_input") or {})

    if name == "run_command":
        tool_name = "Bash"
        tool_input = {"command": args.get("CommandLine", "")}
    elif name == "view_file":
        tool_name = "Read"
        tool_input = {"file_path": args.get("AbsolutePath", "")}
    elif name == "write_to_file":
        tool_name = "Write"
        tool_input = {"file_path": args.get("TargetFile", ""), "content": args.get("CodeContent", "")}
    elif name == "replace_file_content":
        tool_name = "Edit"
        tool_input = {"file_path": args.get("TargetFile", "")}

    ws = agy_data.get("workspacePaths") or []
    cwd = agy_data.get("cwd") or (ws[0] if ws else os.getcwd())

    sid = agy_data.get("session_id") or agy_data.get("conversationId") or ""
    tpath = agy_data.get("transcript_path") or agy_data.get("transcriptPath") or ""

    return {
        "session_id": sid,
        "conversationId": sid,
        "transcript_path": tpath,
        "transcriptPath": tpath,
        "cwd": cwd,
        "workspacePaths": ws,
        "tool_name": tool_name,
        "tool_input": tool_input,
        "stop_hook_active": agy_data.get("stop_hook_active", False),
    }


def handle_pre(agy_data: dict) -> dict:
    try:
        cp = to_claude_payload(agy_data)
        res = _run_hook("dispatch", cp, "PreToolUse")
        hso = (res or {}).get("hookSpecificOutput") or {}
        if hso.get("permissionDecision") == "deny":
            return {"decision": "deny", "reason": hso.get("permissionDecisionReason", "denied")}
        ctx = str(hso.get("additionalContext") or "")
        if ctx:
            return {"decision": "allow", "additionalContext": ctx}
    except Exception:
        pass
    return {"decision": "allow"}


def handle_post(agy_data: dict) -> dict:
    try:
        cp = to_claude_payload(agy_data)
        _run_hook("dispatch", cp, "PostToolUse")
    except Exception:
        pass
    return {}


EXIT_CODE_RE = re.compile(r"exited with code (-?[1-9]\d*)")
EDIT_TOOLS = {"write_to_file", "replace_file_content", "multi_replace_file_content", "Write", "Edit", "MultiEdit"}
CORRECTION_RE = re.compile(r"ไม่ใช่|ทำผิด|ผิดแล้ว|อย่าทำ|ไม่ต้องทำแบบ|ยาวไป|สั้นๆ|\b(no[,.]|wrong|that'?s not|too (long|verbose)|stop doing)\b", re.I)
FIX_COMMIT_RE = re.compile(r"git commit[\s\S]{0,80}?\b(fix|revert)(\(|:)", re.I)
SKILL_FILE_RE = re.compile(r"(?:^|[\s/'\"])skills/[^/\s]+/(SKILL\.md|references/|scripts/|templates/)")
SKILL_BASH_WRITE_RE = re.compile(
    r"(?<![0-9&])>>?\s*['\"]?\S*skills/[^/\s]+/|\b(sed\s+-i|tee|cp|mv|install)\b[^|;&]*skills/[^/\s]+/|open\([^)]*skills/[^)]*,\s*['\"][wa]"
)
SKILL_MD_RE = re.compile(r"(/[^\s'\"$*?{}]*/skills/([A-Za-z0-9][\w.:-]*)/SKILL\.md)")
MIN_TOOL_CALLS = 20
DOC = "docs/skill-learning.md (under your Claude home)"
AGY_SKILL_PASS = ("[skill-capture] learning signal this session ({sig}; {n} tool calls): a skill patch may be worth it "
                  "(for the central agent home, an agy-proposal), see {doc}.{loaded}")


def _text(content) -> str:
    if isinstance(content, str):
        return content
    return " ".join(b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text")


def scan_transcript(transcript: Path, since: int = 0):
    """Scan Antigravity or Claude transcript for tool calls and learning signals."""
    n = errors = corrections = fixes = 0
    written = False
    loaded = {}

    with transcript.open() as f:
        for line in f:
            try:
                rec = json.loads(line)
            except (json.JSONDecodeError, TypeError):
                continue

            after = n > since
            content = rec.get("content")
            if rec.get("type") in ("USER_INPUT", "user") or rec.get("source") == "USER_EXPLICIT":
                said = ""
                if isinstance(content, str):
                    said = content
                elif isinstance(rec.get("message", {}).get("content"), (str, list)):
                    said = _text(rec["message"]["content"])
                if n >= since and "[skill-capture]" not in said and CORRECTION_RE.search(said[:400]):
                    corrections += 1

            msg_content = (rec.get("message") or {}).get("content")
            if isinstance(msg_content, list):
                for b in msg_content:
                    if isinstance(b, dict):
                        if b.get("type") == "tool_result" and b.get("is_error") and after:
                            errors += 1
                        elif b.get("type") == "tool_use":
                            n += 1
                            name = b.get("name")
                            inp = b.get("input") or {}
                            path = str(inp.get("file_path", ""))
                            cmd = str(inp.get("command", ""))
                            if name == "Skill" and inp.get("skill"):
                                loaded.setdefault(str(inp["skill"]).split(":")[-1], "")
                            for m in SKILL_MD_RE.finditer(path if name == "Read" else cmd if name == "Bash" else ""):
                                loaded[m.group(2)] = m.group(1)
                            if n > since:
                                if name in ("Write", "Edit", "MultiEdit"):
                                    written |= bool(SKILL_FILE_RE.search(path) or "agy-proposal" in path)
                                elif name == "Bash":
                                    if FIX_COMMIT_RE.search(cmd):
                                        fixes += 1
                                    written |= bool(SKILL_BASH_WRITE_RE.search(cmd))

            if after and rec.get("type") not in ("USER_INPUT", "user", "PLANNER_RESPONSE") and rec.get("source") != "USER_EXPLICIT":
                has_err = (rec.get("status") == "ERROR" or
                           rec.get("type") == "ERROR_MESSAGE" or
                           bool(rec.get("error")))
                if not has_err and isinstance(content, str) and EXIT_CODE_RE.search(content):
                    has_err = True
                if has_err:
                    errors += 1

            for tc in rec.get("tool_calls") or []:
                n += 1
                name = tc.get("name")
                args = tc.get("args") or {}
                fp = str(args.get("TargetFile") or args.get("AbsolutePath") or args.get("file_path") or "")
                cmd = str(args.get("CommandLine") or args.get("command") or "")

                if name == "Skill" and args.get("skill"):
                    loaded.setdefault(str(args["skill"]).split(":")[-1], "")
                for target_str in (fp, cmd):
                    if target_str:
                        for m in SKILL_MD_RE.finditer(target_str):
                            loaded[m.group(2)] = m.group(1)

                if n > since:
                    if name in EDIT_TOOLS:
                        if fp:
                            written |= bool(SKILL_FILE_RE.search(fp) or "agy-proposal" in fp)
                    elif name in ("run_command", "Bash"):
                        if FIX_COMMIT_RE.search(cmd):
                            fixes += 1
                        written |= bool(SKILL_BASH_WRITE_RE.search(cmd))

    signals = []
    if corrections:
        signals.append(f"{corrections} user correction(s)")
    if fixes:
        signals.append("fix commit")
    return n, written, signals, loaded


def decide_skill_capture(cp: dict):
    """Note for the user (once per session) when the session had a learning signal; None otherwise."""
    if os.environ.get("CLAUDE_SKILL_CAPTURE") == "0" or cp.get("stop_hook_active"):
        return None
    sid = cp.get("session_id") or ""
    transcript = Path(cp.get("transcript_path") or "")
    if not sid or not transcript.is_file() or not get_hooks_bin():
        return None

    state_dir = Path(os.environ.get("AODD_STATE") or (Path(os.environ.get("AODD_HOME") or (Path.home() / ".aodd")) / "state")).expanduser() / "skill-capture"
    marker = state_dir / sid
    if marker.exists():
        return None

    n, written, signals, loaded = scan_transcript(transcript)
    if n < MIN_TOOL_CALLS or written or not signals:
        return None

    state_dir.mkdir(parents=True, exist_ok=True)
    marker.write_text(str(n))
    loaded_txt = (" Skills loaded: " + ", ".join(loaded) + ".") if loaded else ""
    return AGY_SKILL_PASS.format(n=n, sig=", ".join(signals), doc=DOC, loaded=loaded_txt)


def handle_stop(agy_data: dict) -> dict:
    notes = []
    try:
        cp = to_claude_payload(agy_data)

        res_dg = _run_hook("done-gate", cp)
        if res_dg and res_dg.get("systemMessage"):
            notes.append(res_dg["systemMessage"])

        scn_note = decide_skill_capture(cp)
        if scn_note:
            notes.append(scn_note)

        _run_hook("code-search-guard", cp, "stop")
        _run_hook("work-log", cp)
    except Exception:
        pass

    notes = [n for n in notes if n]
    return {"decision": "allow", "systemMessage": "\n".join(notes)} if notes else {"decision": "allow"}


def main():
    event = sys.argv[1].lower() if len(sys.argv) > 1 else "pre"
    try:
        raw = sys.stdin.read().strip()
        data = json.loads(raw) if raw else {}
    except Exception:
        data = {}

    try:
        if "pre" in event:
            out = handle_pre(data)
        elif "post" in event:
            out = handle_post(data)
        elif "stop" in event:
            out = handle_stop(data)
        else:
            out = {"decision": "allow"}
    except Exception:
        out = {} if "post" in event else {"decision": "allow"}

    print(json.dumps(out))


if __name__ == "__main__":
    main()
