# Architecture

> Package scope only.

See [README.md](README.md) for package overview, [PRODUCT.md](PRODUCT.md) for scope, [PROJECT_STRUCTURE.md](PROJECT_STRUCTURE.md) for layout, and [AGENTS.md](AGENTS.md) for contributor rules. `./install.sh` copies this repo into an agent home.

## Layout

See `PROJECT_STRUCTURE.md` (single source for folder layout, role mapping, structure deviations, and test commands).

## Public API & Conventions

- Public hook names and `_aodd_paths.py` signatures are listed in `AGENTS.md` under "Public API"; breaking one is a major version.
- Repository conventions, environment variables, and neutrality rules are in `AGENTS.md` under "Conventions".
- Commit and index rules live in `rules/ai-sdlc/git-ops.md`; `release.py` only commits `VERSION` and `CHANGELOG.md`.

## Domain Language

Technical and package terms used across `aodd-aisdlc` (see `PRODUCT.md` for user-facing workflow roles):

- **Installed copy:** the files `install.sh` copies into an agent home. Never edit the installed copy; change the source here.
- **Done gate:** the `aodd-hooks done-gate` Stop hook, emitting a non-blocking `systemMessage` when the progress file has unchecked boxes, a PASS lacks its test file or run record, code changed without progress updates, or an audit verdict is non-PASS.
- **Verification evidence:** covering PASS scenario results reusable for delivery without a duplicate Test-Before-Deliver run when inputs are unchanged (`rules/ai-sdlc-workflow.md`).
- **Delivery routing:** coding always enters `delivery-workflow`; non-coding changes follow it with `skip` unless a version bump is explicitly requested.
- **Git ops runner:** the cheap-model routine for git and ops mechanics (`rules/ai-sdlc/git-ops.md`).
- **Skill learning:** the procedure turning a correction or verified fix into a patch on the governing skill (`docs/skill-learning.md`).

## Model selection

- **Source:** `rules/effort/models.json` holds every default: work type -> tier and effort, tier -> model per tool. Hooks (`hooks-rs/src/models.rs`), `scripts/model_policy.py`, `audit.py`, `skill_trigger_eval.py` and the schedules job read it; `scripts/test_model_hardcode.py` fails with file:line when a model alias or default effort is written anywhere else.
- **Flow:** `model_policy.py resolve` takes tool + work (or tier). For `agy` it asks `agy_model.py`, which maps the tier to the app's planner or executor selection and finds the listed id.
- **Override order:** an explicit model or effort (flag, then env) wins, each independently; the other value comes from the policy. A full model id is never changed. `AODD_MODELS_FILE` points at another policy file.
- **New version, same family:** `agy_model.py` takes the highest listed version, compared numerically, at the effort already in use; no question.
- **New family:** the current model keeps running and `agy-pending-choice.json` (under `AODD_STATE`) holds a ready message; session start shows it and asks. `model_policy.py choose` records the answer in the app settings; `choose --keep` stops the question for the families now listed.
- **Selected family gone, or only older versions listed than the selected one:** same message, and `resolve` exits 3 instead of falling back to the app's own selection, so unattended callers fail with the reason and the options. A cached list that lacks the selected family is refreshed once first; a failed or empty `agy models` is never read as "gone".
- **Unreadable policy:** scripts exit 1 with one line; hooks fail open and name only the tier.

What a vendor change requires:

| Change | Action |
|---|---|
| Newer version of the family in use, or a different id shape | None |
| New model family, or the selected one is retired | Answer the question with `model_policy.py choose`, or select a model in the app. No code or rule change |
| A tier should use another Claude or Codex model | Edit `rules/effort/models.json` |
| The `Orchestrator` prefix, the `(Low/Medium/High/XHigh)` label suffix, the `agy models` output or the settings keys change | Update `scripts/agy_model.py`, `scripts/agy-model-cases.json` and every other resolver that runs those cases |

`choose` writes only a label that `agy models` lists: the app accepts an unknown label without an error and runs its default model instead.

## Testing & Invariants

- **Rule-hygiene guards (`scripts/test_*.py`):** `test_retired_terms.py` (no retired paths/terms), `test_rule_duplicates.py` (no repeated sentences or 8-word core overlaps), `test_single_source.py` (signature phrases stay in their single home).
- **Hook & parity guards:** `hooks/test_public_api.py` (every public `aodd-hooks` command and `_aodd_paths.py` function exists), `hooks/test_rust_parity.py` (Rust binary matches Python fallback), `cargo test` in `hooks-rs/`.
- **Optional mod tests:** `optional/mods/safety-guard/tests/safety-guard.test.ts` runs via `claude plugin test optional/mods/safety-guard` in `make check` and CI.
- **Install safety:** `scripts/test_install.py` and `optional/schedules/scripts/test_install_schedules.py` use temp dirs and fake `crontab`/`launchctl` binaries (`AODD_SCHEDULES_DRY_RUN=1`), never real host cron or user homes.

## Decisions & ADRs

Architecture Decision Records live in `docs/adr/` when added (none recorded yet; package choices are documented in `AGENTS.md` and `CHANGELOG.md`).
