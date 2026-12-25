---
name: delivery-workflow
description: Use after coding or when delivering any file change through preview, test, commit, push, release, deploy or recovery. Pure wording or documentation changes use skip without a version bump unless requested otherwise; shipped rule, skill or config changes follow the version contract. Runs authorized stages through the repository entrypoint and stops publication on a failed gate.
metadata:
  short-description: Run project delivery stages safely
---

# Delivery Workflow

Run the delivery stages the user asked for, through the repository's own entrypoint (`make start`, `npm start`, or the script it calls). Trace the entrypoint before running it. A menu label or a final success message does not prove what ran.

The parent contract routes coding tasks here automatically; other file changes use this same process, in `skip` mode for pure wording or documentation (see the version contract).
Entering the workflow is not permission to merge, publish or deploy: run only the authorized stages and report pending ones.

## Required in every repo

These are the setup targets. A repo that lacks one is fixed in its own repo, not worked around in the skill.

1. Entrypoint: one command named `start`, in any tool, that offers the choices in § Stages (menu and arguments: `rules/coding/project-blueprint.md` § 2.1). A choice that cannot apply shows `not available: <why>`. An existing runner may keep its own names; map them in the README.
2. Dev / test server: a local dev server and, where the repo has one, a separate test server on its own port. Neither has release side effects.
3. Release gate: declared verification requirements, including the test command and build where the project requires them. Evidence reuse follows `rules/ai-sdlc-workflow.md` § Verification evidence. If QA exists, its test layers are named in the repo's adapter.
4. Version scheme: semver in every surface that shows it, plus a build number where the app needs one.
5. Living docs (PRODUCT / DESIGN / PROJECT_STRUCTURE / ARCHITECTURE) updated before a release starts when the change affects them.
6. Changelog: `CHANGELOG.md` exists, and its generator is declared (`cliff.toml` / git-cliff or the repo's own tool). Every commit that changes behaviour adds its entry; a semver release generates the version heading, `skip` writes under `Unreleased`. Only one generator per repo.

If the repo is missing one of these, report it as a gap. Do not invent the missing piece. Per-repo values (commands, ports, version files, changelog generator) and the gaps found in real repos are in [references/project-adapters.md](references/project-adapters.md).

## Stages

Each stage is requestable on its own. A full cycle (`full-cycle`) composes them and keeps each boundary.

| Stage | `start` choice | Boundary |
|---|---|---|
| Dev / preview | `preview` or `dev` | Local only. No commit, tag, or deploy. |
| Production build | `production` | Builds what ships and opens or runs it locally. Publishes nothing. |
| Test / QA | `test` | Runs the declared gates and reports evidence. Does not change code unless asked. |
| Commit + push | `commit-push-merge`, stopping at the push or PR | Scoped commit and push to the intended branch. Stops before merge. |
| Merge | `commit-push-merge` | From `main`, makes a branch first; on a branch, reuses its open PR. Only in a full cycle or when asked. Uses the repo's review/CI policy. |
| Release | `release` | Version candidate → metadata commit → validate evidence for that candidate → push + tag → GitHub release page. |
| Deploy / install | `deploy` | Deploys the identified release to a named target, then verifies it is serving. |
| Recovery | none | Finds which boundary completed and finishes only the missing step for the same candidate. |

## Version contract

Show the preflight table before any mutation:

```
current:  1.0.0  (build 7)
patch:    1.0.1  (build 8)
minor:    1.1.0  (build 8)
major:    2.0.0  (build 8)
skip:     1.0.0  (build 8)   <- semver unchanged; build +1 only if the repo has one
```

Compute the candidates with the repo's own function (for example the repo's own version helper or release script), not by hand. If the repo has no build number, show `(no build number)`.

| Choice | Semver | Build | Changelog | Tag + GitHub release | Deploy | Ends at |
|---|---|---|---|---|---|---|
| `patch` / `minor` / `major` | new | +1 if present | new release entry | yes | yes, if requested | tag + release page (and a verified deploy when requested) |
| `skip` | unchanged | +1 if present | add entry under `Unreleased`; no version heading | **no** | yes, if requested | merged + deployed + live matches the intended commit |

Rules that follow from this:
- Code and shipped workflows, skills, rules, or configuration that change agent behavior require this release workflow and a `patch` / `minor` / `major` choice from the user. Pure wording or documentation changes default to `skip`. An explicit version request takes precedence. Apply the repository package version to its shipped workflow and skill changes; preserve any existing independent component version scheme. A missing required choice is asked once.
- `skip` never creates or moves a tag and never creates a release page. The deployed build is identified by its commit SHA and build number.
- A published tag is never moved or deleted. `git tag -f` and `git push --force` on a tag are not allowed.
- A repo whose helper cannot express `skip` (for example, patch-only) reports `skip` as unsupported, not as an approximation.

## Candidate and rollback

- Before the tag is pushed, the version and build are candidates and nothing has been published. A failed gate keeps the candidate: fix, commit a new local candidate and rerun the affected gates; do not roll back the metadata and bump again. Only when the release is called off, revert the local metadata this run wrote, never a user's edits.
- After the tag is pushed, do not rewind. Resume the same candidate until the release page and the deploy are verified, or report the exact state and stop. Do not reuse the number for a different commit.
- Record the candidate (version, build, source commit, target) before the first mutation. Where the repo has a release manifest (for example `release-manifest.json`), use it. Otherwise state it in the report.

## Gates and failures

- Before publishing (tag push, release, deploy), verify covering PASS scenario results and any explicitly required project gates for the candidate. Reuse valid results as defined in `rules/ai-sdlc-workflow.md` § Verification evidence; run only missing or invalidated checks, with no separate Test-Before-Deliver run. A required build still needs an identified artifact from the delivered inputs. A failure stops the publish. It does not block a WIP commit on a feature branch or local development.
- After merging `origin/main` into an open PR branch, re-run the full check and test suite before merging the PR to catch cross-PR conflicts (such as deleted files still referenced by newly merged tests).
- Known-failing tests are declared in the repo's adapter with a reason. An undeclared failure is a failure. Skipped tests: `rules/ai-sdlc-workflow.md` § Verification evidence.
- If the repo's order differs from this (for example, it merges to main before its final build), report it as a known gap with file:line evidence. Do not rewrite the repo's route without the user's decision.

## Version-surface parity

Before publishing, every surface that shows the version must match the candidate: package/manifest files, app constants, changelog, and generated notes. Also check any shared backend or package:
- Shared package: the pinned commit matches the one the release was built against.
- App and daemon: the marketing version, build, and daemon/IPC protocol match what is installed. A mismatch blocks the release.

## Tag and GitHub release

- Verify the tag on the remote: `git ls-remote --tags origin <tag>` must show the release commit. Verify the release page: `gh release view <tag>` must show the same tag and the changelog notes.
- Find out where the release is created before relying on it. If the repo has no workflow that runs on tag push, the release page exists only when the machine that ran the helper completed it. Check the repo's workflows for a tag trigger, and do not assume CI published it.
- Do not run a helper that breaks the tag rule in § Version contract; report it as a gap in the repo's adapter.

## Done means

- Semver release (`patch`/`minor`/`major`): the remote tag is on the release commit, a GitHub release carries that tag, and the deployed build shows the candidate version. Check the live target, not only the command's exit code.
- `skip`: the commit is merged to main, the deploy is verified against that commit, and no tag or release was created.

## Approval and external effects

- A requested stage authorizes only that stage. A full cycle authorizes its merge, release, and deploy only in the target it names. Anything outside the plan needs a stop and a question.
- Never use `--admin` to merge and never let a default select production (tags: § Version contract). State the deploy target before deploying.
- Do not spend money, contact outside parties, or migrate production data without explicit approval.
- A missing patch/minor/major/skip choice or target is asked once; never trust a non-TTY default.
- Production needs explicit authorization unless the user named it; a local app install or service restart counts as production. Get approval before stopping running work unless the request included it, and never install over a running app without a backup.
- A failed publish or deploy never justifies a force-push of a production ref (version: § Candidate and rollback).

## References

Before a release, deploy or recovery, read [references/release-deploy.md](references/release-deploy.md).

- Shell scripts and installers: use `/sdlc-review` with [the shell checklist](references/shell-code-review.md).
- Tracing an entrypoint: [references/script-tracing.md](references/script-tracing.md)
- Dev / preview and test: [references/dev-test.md](references/dev-test.md)
- Commit and push: [references/commit-push.md](references/commit-push.md)
- Full cycle: [references/full-cycle.md](references/full-cycle.md)
- Partial failure and recovery: [references/recovery.md](references/recovery.md)
