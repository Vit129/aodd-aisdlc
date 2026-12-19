# How the audit works

`python3 scripts/audit.py --transcript <session.jsonl> --auditor <choice> [--model <id>] [--effort <level>] --repo <repo> --claims "<your Done claims>" --confirmed`

Audit is on demand: the user asks, or the worker proposes it for risky work. Without `--confirmed` nothing runs (exit 2). The flag records the worker's word, it does not prove the user said yes.

1. **The worker never writes the brief.** `audit.py` builds it from the CEO's own messages (verbatim, from the transcript), the git log and diff of the session (including uncommitted and untracked files), and the worker's claims, labelled untrusted.
2. **User-chosen auditor.** An audit by another model is always the user's choice, never automatic. Pass `--auditor` or set `AODD_AUDITOR_PICK` to one of `agy`, `codex`, `claude-opus`, `claude-sonnet`, or `claude-haiku`. If neither is set (or the value is invalid), `audit.py` prints one recommendation line and exits 2 without running any model:

   | Worker | Recommended auditor |
   |---|---|
   | Claude Opus / Fable | `agy` |
   | Codex | `claude-opus` |
   | Claude Sonnet / Haiku | `claude-opus` |

   Naming the same model as the worker is allowed and is not treated as a fallback. If the chosen `agy` or `codex` binary is not installed, `claude-opus` runs instead and the report labels it as a missing-binary `same-family` fallback.

   - **`agy`:** `--model <id>` wins, else `AODD_AUDITOR_MODEL`, else `scripts/agy_model.py resolve("big", effort)`. When it cannot be resolved, `--model` is omitted so `agy` uses the app's selection; when the selected family is no longer listed, the audit does not run and prints the choices (`scripts/model_policy.py choices`). `--effort` is never passed to `agy` together with a resolved id.
   - **Claude (`claude-opus`, `claude-sonnet`, `claude-haiku`):** alias from the auditor name (or exact id from `--model`); `--effort` is always passed (default: the `review` effort in `rules/effort/models.json`).
   - **Report label:** records the chosen auditor plus `model=` and `effort=`.

3. **Verifier and the DISPUTED rule.** agy and Codex sometimes invent evidence, so when either audits, a cold Claude Opus re-checks every row. They have also caught real Claude mistakes, so a Claude verifier may not clear their FAIL on its own: auditor FAIL + verifier PASS = **DISPUTED**, and the CEO decides. The verifier can only add failures, never erase one silently. Combined verdicts: PASS, FAIL, DISPUTED, UNVERIFIABLE.
4. **Read-only, void on write.** The auditor runs with `AODD_AUDITOR=1`; `aodd-hooks auditor-readonly` denies edits and Bash commands that write files or git history. Afterwards `audit.py` compares `git status` and `HEAD` and the reports directory; any change voids the audit (verdict FAIL, "Audit void").
5. **Report.** Written to `$AODD_REPORTS/audit-<date>-<sid8>.md` with a `verdict:` frontmatter line. Exit code 0 = PASS, 1 = FAIL/DISPUTED/UNVERIFIABLE, 2 = could not run.

### done-gate behaviour

`aodd-hooks done-gate` is a Stop hook. It emits a `systemMessage` note once per session (never blocks), and only for progress files this session wrote to:

- a touched `ai-sdlc-task-progress.md` still has `- [ ]` boxes: finish them or say plainly the feature is not done;
- the audit verdict is FAIL / UNVERIFIABLE / DISPUTED on a tracked or 5+ file session: report it to the CEO as it is;
- code files were edited with no `ai-sdlc-task-progress.md` touched (not doc-only or config-only): reminds once per session to create a progress file or state the triage reason.

It never asks for an audit.

It fails open on any error. `DONE_GATE_AUDIT=0` disables the verdict check.

## Infrastructure failures
A failed agy or Codex runner (process error, timeout, usage limit or sandbox error) preserves its error in the report and falls back to the cold verifier verdict, explicitly labelled `same-family`. A substantive UNVERIFIABLE stays UNVERIFIABLE; auditor FAIL plus verifier PASS remains DISPUTED. The Codex sandbox can write only in an isolated temporary directory, allowing check caches/output there while the audited repository remains read-only.
