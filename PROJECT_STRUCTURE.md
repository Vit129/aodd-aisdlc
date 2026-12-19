# Project Structure (`aodd-aisdlc`)

> Package scope only.

See [README.md](README.md), [PRODUCT.md](PRODUCT.md), [ARCHITECTURE.md](ARCHITECTURE.md), and [AGENTS.md](AGENTS.md).

## Folder tree & roles

```text
aodd-aisdlc/
  rules/         always-loaded contract (ai-sdlc-workflow.md), coding/product-design rules, ai-sdlc/, effort/
  skills/        chief-of-staff, ai-sdlc (+ references/, phases/), agent-ops, domain skills, reverse-engineer-anything
  agents/        auditor and advisor subagent definitions
  hooks/         _aodd_paths.py path resolver + Python parity/contract tests (test_*.py)
  hooks-rs/      Rust aodd-hooks binary (dispatch, guards, memory resolve/notes/mcp, secret-scan)
  scripts/       audit.py, agy_model.py (tier -> agy model id), release.py, fetch-hooks-binary.sh, rule guards (test_*.py), curator & trigger eval
  optional/      installable modules (memory, schedules) and standalone mods (mods/safety-guard/)
  docs/          skill-learning procedure, audit procedure, Codex and Antigravity notes
  install.sh     installer for Claude Code, Codex, and Antigravity (--dry-run, --check, --project)
  Makefile       entrypoint (start, check, patch, minor, major, preview)
```

## Role to path

| Role | Path | Notes |
|---|---|---|
| core (workflow & rules) | `rules/`, `skills/`, `agents/` | Markdown rules, skills, and subagent prompts |
| hooks runtime | `hooks-rs/src/` | Compiled `aodd-hooks` binary + Rust unit/integration tests |
| path & CLI helpers | `hooks/_aodd_paths.py`, `scripts/` | Python 3.10+ stdlib only; no third-party dependencies |
| model tiers | `rules/effort/`, `scripts/agy_model.py` | Work-to-tier rules and the agy resolver; see `ARCHITECTURE.md` "Model selection" |
| optional modules | `optional/<module>/` | Installed flat into target agent home only when chosen |
| tests | `hooks/test_*.py`, `scripts/test_*.py`, `optional/*/scripts/test_*.py`, `optional/mods/*/tests/*.test.ts`, `hooks-rs/` | Co-located per structure deviation below |

## Structure deviations

- §1 tests: tests sit next to each hook and script (`hooks/test_*.py`, `scripts/test_*.py`, `optional/*/scripts/test_*.py`, plus Rust tests in `hooks-rs/`) instead of a top-level `tests/` directory. The installer copies hooks flat into the agent home, so a separate `tests/` tree would have to be excluded from every install. Revisit when `install.sh` can skip a test directory without special-casing.

## Entry points & test commands

- **Package entrypoint:** `make start` (interactive menu) or `make check` (CI/non-interactive gate)
- **Installer:** `./install.sh` (`--dry-run`, `--check`, `--detect`, `--with`, `--all`, `--yes`, `--project <repo>`)
- **Python tests:** `for t in hooks/test_*.py scripts/test_*.py optional/*/scripts/test_*.py; do python3 "$t" || exit 1; done`
- **Mod TypeScript tests:** `for m in optional/mods/*; do [ -d "$m/tests" ] && claude plugin test "$m"; done`
- **Rust build & tests:** `cargo build --manifest-path hooks-rs/Cargo.toml && cargo test --manifest-path hooks-rs/Cargo.toml`
- **Syntax & dry-run:** `python3 -m py_compile hooks/*.py scripts/*.py optional/*/scripts/*.py && bash -n install.sh install-agy.sh`
