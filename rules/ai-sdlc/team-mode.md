# Team mode: parallel workers that may message each other

Read only when a plan is about to run work in parallel. Builds on "Parallel worktree teams" in `delegation.md` (ownership, single-writer files, sequential merge); those rules still apply.

## Pick the cheapest level that fits
1. Single agent (default): small, serial, or shared-file work.
2. Sub-agent fan-out: >= 3 disjoint pieces that never need each other's results.
3. Team mode: disjoint pieces whose workers must agree on something mid-way (an API shape, a schema).
Accuracy is about equal across the three; choose by speed and tokens.

## When
- Dev phase only, after the plan gate. The human approves workers, models and a token budget at that gate.
- Needs an installed team runner (a tool that runs a claimable task list with a merge queue). Without one, use level 1 or 2; no error.

## How
- Each task lists its owned files; shared hot-spot files stay with the main session.
- Workers only edit; the runner commits, merges one task at a time and runs the tests after each merge.
- Cost is set by the number of turns, not message length: keep blocking messages rare and let ordinary mail wait for the next turn.
- A second merge conflict or a budget stop goes back to the human.
- After the merge, the independent audit runs on demand as usual (`docs/audit.md`).
