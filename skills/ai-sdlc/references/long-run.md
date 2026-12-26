# Long run: from the last approval to a PR the user can open

Read when Gate 2 is approved, and at the end of any path whose change the user can open (§ Hand over).

## One stop or two

- **One stop (default):** no new screen and no large flow change. Prepare the plan, the mock and the scenario list with
  its seams, then show them together. One answer approves Gate 1 and Gate 2; record both, each with its own scope.
  Until then the scenario list is a draft in the plan: no design files, skeleton or code.
- **Two stops:** a new screen, a large flow change, or the user asks to see the mock first. Gate 1 on the mock, then
  Phase 3, then Gate 2. Scenarios written for a mock that changes are wasted work.

When only part of it is approved, change the rest and show that part again.

## What the approval covers

List this next to the scenarios, so that nothing in it is asked again (with two stops, list the branch commits at Gate 1
already, because the design files are committed before Gate 2):

- scope: what will change and what will not;
- models, effort and the maximum number of runs, the reviewer included (this is the yes in `rules/ai-sdlc/delegation.md`);
- a token or time limit, when the user wants one;
- commits on the feature branch, pushing that branch, a draft PR, and a local preview.

It never covers merge, release, deploy, spending money, deleting data or contacting anyone outside.

## The run

Phase 4, Phase 5 with the real app check, then `/sdlc-review` with a fresh reviewer; fix every High and Med finding,
rerun the affected checks, and hand over. Start each next step yourself: a `Next:` line is progress, not a question.
Decide reversible details inside the scope and log them in `## Decisions`; rewrite `## Checkpoint` at each phase boundary.

Stop early only when:

- the scope, or something the user sees, must differ from what was approved;
- the 3-strikes rule applies (`skills/ai-sdlc/references/course-check.md`);
- the next step is outside the approval, or its limit is reached;
- an environment, access or data is missing and no other approved task can go on. Otherwise record `BLOCKED: <what is
  missing>` and continue with the other tasks.

An early stop still reports what is done, what is not, and the one decision needed.

## Hand over: a PR and a running preview

1. **Documents, in the same PR:** every root living doc that the change's path names (`rules/ai-sdlc-workflow.md` § Paths; roles in
   `rules/product-design.md`), the README when setup or use changed, and the changelog the way the project generates it. A
   project without its `PROJECT_STRUCTURE.md` or `ARCHITECTURE.md` gets them now, and `PRODUCT.md` or `DESIGN.md` when it has
   a product or a UI, written from what the repository shows, never invented.
   A runnable project without a `start` runner, or with a choice missing from it, gets it in its own PR, not in this one; until
   then the preview uses the project's own dev command.
2. **Draft PR:** what changed for the user, the evidence per scenario, screenshots for UI, what is blocked or not checked, and
   one line per document: updated, created, or `no change: <why>`.
3. **Running preview from the PR's commit:** start it through the project's `start` runner with its preview choice, never
   merge, release or deploy (`skills/delivery-workflow/SKILL.md` § Stages), on a free port, on `127.0.0.1`, with test data,
   isolated as in `skills/delivery-workflow/references/dev-test.md`. Open it yourself and confirm that it
   shows the change before giving the URL. Leave it running: this is the one server the run does not clean up.
   - Not a web app: give what the user can open instead, such as the built app, or the exact command and its output.
   - The user cannot reach this machine's localhost (a cloud session): say so, and give the start command and screenshots.
   - Nothing to open (rules, docs, a refactor): say so in one line.
4. **Report** in the Boss mode shape, with the PR link, the URL, three to five steps to try, the test account's name (never
   its password), and how to stop the server and start it again (it may end with the session).

Then wait: the user looks, and decides on changes, merge and release. A requested change goes through the same run and
updates the same PR and preview. Stop the server, by its PID, when the user is done or the PR is merged.
