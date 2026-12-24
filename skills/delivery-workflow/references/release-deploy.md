# Release and Deploy

Gates, safety and approval rules stay in [the skill](../SKILL.md).

## Preflight

- Trace the entrypoint and every helper it calls (see [script-tracing.md](script-tracing.md)). Check for dry-run and resume support, and what each one skips or changes.
- Check branch, worktree, local/remote refs, tags, hosted releases and live revision.
- Look for a pending candidate: a version written to the repo's release manifest or state, a tag without a release, a release without a verified deploy, or a live version that differs. If one exists, resume it only when recovery was requested. Otherwise report it and ask. Do not allocate a new number over it.

## Candidate and validation

- Before any version file changes, record the candidate: baseline, semver, build (if any), bump type, source commit, shared dependency commit, target, and stage status. Use the repo's release manifest; without one, keep it in the report and, if the repo allows, a file in its ignored state directory.
- Prepare metadata (version fields, build number, changelog, generated notes) and commit it as one local candidate commit. Stage explicit paths only; see [commit-push.md](commit-push.md).
- Match existing PASS scenario and required gate results to that candidate using `rules/ai-sdlc-workflow.md` § Verification evidence. Record the tested revision, relevant inputs and unchanged inputs carried from earlier revisions. Run only missing or invalidated checks. For a required build, identify the artifact built from candidate inputs and include the repo's required security or audit checks.

## Release notes and gates

- `git-cliff` is the default for `CHANGELOG.md` and GitHub Release notes on new or unconfigured tagged-release pipelines. It parses commit types through `cliff.toml` (`feat` → Added, `fix` → Fixed, `refactor`/`perf` → Changed, `docs` → Documentation; `test`/`chore`/`build`/`ci`/`style` skipped). Keep an existing maintained tool when it generates the correct range from the last completed release. Do not migrate tools during an ordinary release. Skip changelog generation for repos with no GitHub Releases or a fork whose release pipeline belongs upstream. Check for an existing release script before adding one.
- Security gates include secret scan, dependency vulnerabilities, and SAST. For externally reachable apps, APIs, or ports, test auth and trust boundaries, including surfaces Phase 2 flagged.
- With an NFR or performance budget, or a changed hot path, measure against it and compare with the last release, e.g. API p95 and error rate, or bundle size and Core Web Vitals. If nothing is measurable, say so in the release report.
- When the release ships rule, skill, prompt or doc files, re-read each changed since the last tag (`git diff --name-only <last-tag>..HEAD`) against the home file of every rule it touches, and fix a conflict before the version commit. A grep check finds leftover words; only this read finds a contradiction in meaning.
- Propose an audit to the CEO. If approved, `scripts/audit.py --confirmed` must PASS on the final release diff. State when an audit is skipped. An earlier PASS remains valid only if relevant inputs and claims have not changed. After a rebase, compare `git patch-id --stable` of the audited diff and the new one: a different id needs a new audit; the same id keeps the audit if the inputs above still hold, but tests still run on the new base.
- Generate the version changelog with `git-cliff --tag vX.Y.Z --output CHANGELOG.md`, unless a maintained tool is kept.
- Do not swallow `gh release create`/`edit` errors with `2>/dev/null`. Preserve stderr on failure and guard release notes length. GitHub caps a release body at 125000 characters.
- Never skip a version with `--version X.Y.Z`; use `major`, `minor` or `patch`. An explicit version needs a genuine exception (an externally required number, recovery from a botched tag), with the reason in the release commit message.

## Publish, deploy, and recovery

- Before publishing, every version surface (manifest, app constants, changelog, hosted release, deployed artifact) must name the same source commit. Record shared dependency commits when needed.
- Build committed source with locked dependencies. Pin and record any generated or external local input, or verify it is clean and synchronized. Never deploy bytes from uncommitted or moving sources.
- For a semver release, push the validated commit, create its tag on that commit, then create the hosted release using notes from the previous completed tag. A tag already pointing to another commit is a stop condition.
- `skip` creates no tag or release page. Deploy the already-merged commit only when asked, identified by commit SHA and build number if present.
- Stage before production when both exist. After deployment, check git status --porcelain; deploy hooks use npm ci when the lockfile must not change.
- For deploy-only, deploy an identified tagged or released artifact to a named target. Arbitrary snapshots are separate, labelled actions outside production.
- A gate that fails keeps the candidate: fix, commit a new local candidate and rerun the affected gates; do not roll back metadata and bump again.
- On retry, inspect the existing version, commit, tag, hosted release, and deployment, then finish the missing step for that same candidate.
- **Idempotent deploy and ops steps:** re-running after a crash must converge; `skills/scheduled-jobs/SKILL.md` item 9 (Safe to run twice) applies, compared against the live target.
- If it fails before the release commit with ambiguous metadata edits, preserve them, report affected paths, and give a safe recovery path.
- Verify the live version, build, and commit (or equivalent health/revision signal). CLI success is not proof. Every related component must agree.
- If the live check fails, inspect the check itself (expected SHA/commit variable names, the deploy environment's tag policy, e.g. `v*`) before blaming propagation delay or redeploying.
- Mark a candidate complete only when every configured target verifies. Until then, the baseline does not advance.
- Report each stage as PASS, FAIL, BLOCKED, or NOT RUN with command and output, release-bearing version/build, target, live evidence, last completed version, and any pending candidate with its next missing step.
