# Attack brief: tests

Question: if the product breaks, does this test fail? Use on every changed test file, and on product changes whose
safety rests on existing tests. Style, locators and naming stay in the domain checklist.

## Attack

1. **Break the product on purpose.** For each important test (money, security, data writes, a bug fix, a critical
   flow), make one small wrong change to the behavior it claims to cover: flip a condition, drop the save, return the
   old value. Run the test. If it still passes, that is a finding.
2. **Weak assertions.** Checks only that something is visible, has status 200, or is not null, while the claim is
   about a value or a stored result.
3. **Hidden by mocks.** The mock returns the answer the test then asserts, or replaces the code under test.
4. **Passes for the wrong reason.** A missing `await`, an assertion inside a branch or callback that never runs, a
   skipped or focused test, a retry that hides a real failure.
5. **Depends on luck.** Run it alone, repeated, and in another order when that is cheap: shared data, clock, time
   zone, leftover state.
6. **Missing scenario.** Compare with the approved scenarios or the spec: which requirement or failure path has no
   test? Name the requirement; do not ask for coverage in general.

**Prove it:** give the exact change made to the product, the test command, and its passing output. Make the change
only in a disposable copy (`skills/sdlc-review/references/reviewer.md` § Disposable copy), never in the checkout
under review. Several surviving changes with one fix are one finding. If the test cannot run there, label the finding `traced, not run`.

Severity: a test that cannot fail on a critical flow is 🔴 High, on other behavior 🟡 Med.
