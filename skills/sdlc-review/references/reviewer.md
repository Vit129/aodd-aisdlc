# How the review runs

Every `/sdlc-review`, except a documentation-only diff, uses one fresh reviewer subagent: it did not write the change, so it does not share the
author's assumptions. Asking for a review is the yes for this one run; still announce its model and effort
(tier and effort for reviews: `rules/ai-sdlc/delegation.md`, `rules/effort/models.json`).

**Documentation-only diff** (every changed file is prose for people, such as a README, notes or a changelog): main
reviews it alone, in the same report shape. Rules, skills, agent instructions, hooks and config are code, whatever
their file type, so one such file in the diff brings the reviewer back.

## Steps

1. **Frame.** Main writes the scope (exact endpoints) and the intent in two or three sentences from the request, spec,
   commits and PR text. Intent unclear: ask before starting the reviewer.
2. **One reviewer.** Give it the scope, the intent, the spec path, the approved design paths (if any), the matching checklists, `attack-dev.md` and/or
   `attack-qa.md`, `rules/coding/review-report.md`, `skills/ai-sdlc/references/review-coverage.md`, and: "Work in a
   disposable copy. Give the command and output for each finding, or label it `traced, not run`. No findings is a
   valid result. Do not fix anything." Do not tell it what you think is wrong or right.
3. **Main checks every finding.** Rerun its command, or re-read the cited lines when it was only traced. Keep it when
   the failure is real and breaks the intent; drop the rest.
4. **Report** in the normal shape, plus `Dropped: <count>, <why>` when something was dropped.

No subagent available, or you are already a subagent: do the review yourself and say that it was not independent.

## Disposable copy

Copy the whole tree under review (callers and tests are needed to run it) into a new temp dir outside the repository; do not use `git worktree`, `stash` or
`checkout`, because a review does not change Git state.

```bash
C=$(mktemp -d)
git archive <head> | tar -x -C "$C"                                            # a commit or PR head
git ls-files -co --exclude-standard -z | rsync -a --from0 --files-from=- ./ "$C"/   # or a workspace, uncommitted included
```

Install dependencies inside the copy. Never copy `.env` files or point the copy at real data or services. Read what
a PR from an unknown author runs before running it. Delete the copy after the report.

## Interrogate (off by default)

Several reviewers attack the same change at once. Run it only when the user asks for `interrogate`; never start it
on your own. It costs several times a normal review, so announce the number of runs first and wait for a yes.

- Replace step 2 with two or more reviewers in parallel, on different models when available, each with its own copy.
  None sees another's report.
- In step 3 accept only findings your own run proves; `traced, not run` is dropped.
- Merge findings with one root cause, note which reviewers found each, and count `Dropped:` per reviewer.
