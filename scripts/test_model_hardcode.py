#!/usr/bin/env python3
"""TC-MPS-04: a model alias or a default effort written outside rules/effort/models.json fails with file:line.

Scans hooks, hooks-rs/src, scripts and optional/*/(hooks|scripts). Tests and docs are not scanned. Every other
exception is listed in ALLOW with its reason: add a line there only for vendor syntax, a user-facing choice name or
parsing of a name that another program wrote."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
POLICY = json.loads((ROOT / "rules/effort/models.json").read_text(encoding="utf-8"))
ALIASES = sorted({m for row in POLICY["tools"].values() for m in row.values() if not m.startswith("app:")})
EFFORTS = ("low", "medium", "high", "xhigh", "max")

# a string literal that holds an alias as a whole word, e.g. "haiku" or "claude-opus"
LITERAL_RE = re.compile(r"""\"(?:\\.|[^"\\])*\"|'(?:\\.|[^'\\])*'""")
ALIAS_WORD = re.compile(r"(?<![A-Za-z0-9_])(?:%s)(?![A-Za-z0-9_])" % "|".join(ALIASES))


class ALIAS_RE:  # same .search() shape as EFFORT_RE
    @staticmethod
    def search(line):
        return next((m for m in LITERAL_RE.finditer(line) if ALIAS_WORD.search(m.group(0))), None)


# a default effort: the word effort and a quoted level on one line (`effort or "medium"`, `effort = "low"`)
EFFORT_RE = re.compile(r"""(?i)effort[^\n#]*["'`](?:%s)["'`]""" % "|".join(EFFORTS))

# (path, regex that the offending line must match) -> reason
ALLOW = [
    ("scripts/audit.py", r'AUDITORS = |claude-"\s*\+\s*next|"claude-opus"|"claude-fable"|claude-opus|claude-sonnet|claude-haiku',
     "user-facing auditor choice names (claude-opus ...) and the parsing of the model name a transcript recorded"),
    ("scripts/audit.py", r'"agy" if worker|opus verifier', "recommended auditor choice name and a report label, not a default model"),
    ("scripts/agent_ops_gather.py", r".", "parses model names that transcripts recorded"),
    ("hooks-rs/src/transcript_signals.rs", r".", "parses model names that transcripts recorded"),
    ("hooks-rs/src/work_log.rs", r".", "parses model names that transcripts recorded"),
    ("hooks-rs/src/done_gate.rs", r".", "reads model names that the audit report recorded"),
    ("scripts/agy_model.py", r"effort|EFFORT", "agy label syntax: the (Effort) suffix and the ladder of levels, not a default"),
    ("scripts/model_policy.py", r".", "the reader itself: the ladder of valid levels"),
]


def files():
    for pat in ("hooks/*.py", "hooks-rs/src/**/*.rs", "scripts/*.py", "optional/*/scripts/*.py", "optional/*/hooks/*.py"):
        for f in sorted(ROOT.glob(pat)):
            n = f.name
            if n.startswith("test_") or n in ("tests.rs", "model_policy.py") or "/tests." in f.as_posix():
                continue
            yield f


def allowed(rel, line):
    return any(rel == p and re.search(rx, line) for p, rx, _ in ALLOW)


def scan():
    hits = []
    for f in files():
        rel = f.relative_to(ROOT).as_posix()
        for no, line in enumerate(f.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if line.lstrip().startswith(("#", "//", "///")):
                continue
            for rx in (ALIAS_RE, EFFORT_RE):
                m = rx.search(line)
                if m and not allowed(rel, line):
                    hits.append(f"{rel}:{no}: {m.group(0).strip()!r}")
    return hits


def agent_mismatches():
    """Agent frontmatter needs a literal model; it must equal the policy model for tier big (file:line on mismatch)."""
    want = POLICY["tools"]["claude"]["big"]
    out = []
    for f in sorted((ROOT / "agents").glob("*.md")):
        for no, line in enumerate(f.read_text(encoding="utf-8").splitlines()[:12], 1):
            if line.startswith("model:") and line.split(":", 1)[1].strip() != want:
                out.append(f"{f.relative_to(ROOT).as_posix()}:{no}: {line!r} (policy big tier: {want!r})")
    # the body names the tier, not the default alias (an explicit stronger-model option may still name its own)
    for f in sorted((ROOT / "agents").glob("*.md")):
        for no, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            if no > 12 and re.search(r"(?i)(?<![A-Za-z0-9_-])%s(?![A-Za-z0-9_-])" % re.escape(want), line):
                out.append(f"{f.relative_to(ROOT).as_posix()}:{no}: body names the policy big-tier model {want!r}; say 'big tier' instead")
    return out


if __name__ == "__main__":
    # the scanner itself: it must flag an alias and a default effort, and let an allowlisted line pass
    for alias in ALIASES:  # names come from the policy, so a policy change never breaks this self-check
        assert ALIAS_RE.search(f'cmd = ["--model", "{alias}"]') and not ALIAS_RE.search(f'if a == "x" and {alias} == "y"')
    assert EFFORT_RE.search('effort = effort or "medium"') and not EFFORT_RE.search("effort = policy[work]")
    assert not ALIAS_RE.search("let tier = small_model;")
    assert allowed("scripts/audit.py", 'AUDITORS = ("agy", "claude-opus")') and not allowed("scripts/other.py", "x")
    # agent frontmatter check: a mismatch is reported with file:line (checked against a changed policy value)
    real = POLICY["tools"]["claude"]["big"]
    POLICY["tools"]["claude"]["big"] = "other"
    assert len(agent_mismatches()) == len(list((ROOT / "agents").glob("*.md"))) and any(re.match(r"agents/auditor\.md:\d+:", m) for m in agent_mismatches())
    POLICY["tools"]["claude"]["big"] = real
    hits = scan() + agent_mismatches()
    if hits:
        sys.exit(f"{len(hits)} model alias or default effort outside rules/effort/models.json:\n  " + "\n  ".join(hits))
    print("ok - no model alias or default effort outside models.json")
