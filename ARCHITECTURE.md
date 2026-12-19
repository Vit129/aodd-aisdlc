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
- **Done gate:** the `aodd-hooks done-gate` Stop hook, emitting a non-blocking `systemMessage` when the progress file has unchecked boxes, code changed without progress updates, or an audit verdict is non-PASS.
- **Verification evidence:** covering PASS scenario results reusable for delivery without a duplicate Test-Before-Deliver run when inputs are unchanged (`rules/ai-sdlc-workflow.md`).
- **Delivery routing:** coding always enters `delivery-workflow`; non-coding changes follow it with `skip` unless a version bump is explicitly requested.
- **Git ops runner:** the cheap-model routine for git and ops mechanics (`rules/ai-sdlc/git-ops.md`).
- **Skill learning:** the procedure turning a correction or verified fix into a patch on the governing skill (`docs/skill-learning.md`).

## Model selection

Rules name a tier (`big`, `middle`, `small`) and an effort, never a model release. The concrete model is looked up when a job starts:

```text
rules/effort/*.md (work -> tier + effort)
  Claude -> aliases opus / sonnet / haiku
  agy    -> scripts/agy_model.py: app selection (settings.json) -> match label in `agy models` -> model id
```

- **App selection is the source.** With an Orchestrator selected, `big` uses its planner and `middle`/`small` use its executor. With a single model selected, every tier uses that model and only the effort differs.
- **Match by label, not id.** Version numbers are ignored and ids are never built from parts, because their shape varies between releases.
- **Fail open.** When nothing matches, `agy_model.py` prints one warning and returns nothing; the caller omits `--model`.
- **Two implementations, one contract.** `agent-bridge` has the same resolver in JavaScript (`plugins/agy/scripts/lib/agy-models.mjs`) so each package works alone. Change the contract in both. They share the cache `~/.local/state/agent-usage/agy-models.json` (24 hours).

What a vendor change requires:

| Change | Action |
|---|---|
| New or renamed model family (for example a "Krypton" planner and a "Cobalt" executor) | Select it in the app. No code or rule change |
| Different id shape or version number | None |
| Selected model retired | Select another one; until then jobs run without `--model` |
| New model missing from the list | Delete the cache file, or wait up to 24 hours |
| The `Orchestrator` prefix, the `(Low/Medium/High/XHigh)` label suffix, the `agy models` output or the settings keys change | Update both resolvers and their tests |

## Testing & Invariants

- **Model names:** `scripts/test_agy_model.py` resolves invented family names, so a dependency on a real one fails the test.

- **Rule-hygiene guards (`scripts/test_*.py`):** `test_retired_terms.py` (no retired paths/terms), `test_rule_duplicates.py` (no repeated sentences or 8-word core overlaps), `test_single_source.py` (signature phrases stay in their single home).
- **Hook & parity guards:** `hooks/test_public_api.py` (every public `aodd-hooks` command and `_aodd_paths.py` function exists), `hooks/test_rust_parity.py` (Rust binary matches Python fallback), `cargo test` in `hooks-rs/`.
- **Optional mod tests:** `optional/mods/safety-guard/tests/safety-guard.test.ts` runs via `claude plugin test optional/mods/safety-guard` in `make check` and CI.
- **Install safety:** `scripts/test_install.py` and `optional/schedules/scripts/test_install_schedules.py` use temp dirs and fake `crontab`/`launchctl` binaries (`AODD_SCHEDULES_DRY_RUN=1`), never real host cron or user homes.

## Decisions & ADRs

Architecture Decision Records live in `docs/adr/` when added (none recorded yet; package choices are documented in `AGENTS.md` and `CHANGELOG.md`).
