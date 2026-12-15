# Port with the old system as the oracle

Read when the work moves existing behaviour to another language, framework, runtime or test tool and the behaviour must stay the same: a rewrite, a port, a test-suite migration. The old system is the answer key; the new one is done when it gives the same output on real input, not when its tests pass.

## Why the old tests are not enough

Tests written for the old system follow its internal shape. A port can pass almost all of them and still disagree with the old system on most real inputs. Measure agreement on real input (`parity`), and report the test pass rate only next to it.

## Plan (before any port code)

1. Name the comparison points: the stages where both systems produce an output you can compare (parsed request, internal model, rendered prompt or query, final response; for a test suite, each test's verdict).
2. Choose the input: recorded or live real input. Private content is compared by hash, length and structure, never read.
3. Decide the scope by measuring the boundary: porting one part is worth it only if the calls across the language boundary cost less than the part saves. If every request crosses the boundary several times, port the whole path.
4. Write down the cutover bar (parity rate, which remaining differences are accepted) in the plan. The CEO approves it, and later approves the cutover itself: switching live traffic is the "irreversible" row of the triage table.

## Differential harness

- Feed the same input to both systems. A call to an outside service is made once and its response is given to both, so both sides process identical data.
- Compare every comparison point, in order, byte for byte (or field by field after a declared normalisation such as key order). Report the **first divergence**: the earliest stage that differs. Later differences are usually its consequence; fix the first one first.
- Give every divergence a **fingerprint**: stage, first differing byte or field, and the output length on each side. Divergences with the same fingerprint share a cause and form one bug class.
- Track parity per run in the plan. A dip after a fix is normal: fixing one class exposes the ones it hid. Judge the trend, not one run.
- Negative control (`dev-qa-pattern.md` § 4. QA Verification Pattern — Dual-Layer Testing, item Negative Controls): break one value on purpose; the harness must report a divergence.

## Fixing, one bug class at a time

- One worker per fingerprint class, with both code bases readable. It fixes the new side, adds a test that fails without the fix, and opens a PR. A human reviews each PR.
- The harness, its comparator, the recorded input and the expected outputs are read-only to fixers.
- Reject a PR that makes outputs match without fixing the cause: copying expected output into code or data files, special-casing the recorded inputs, loosening the comparator or the normalisation, weakening or deleting an old assertion. Add each rejected pattern to the project's agent rules file and to a test, so it is caught next time.
- A test-suite port follows the same steps: each old test's verdict on the same build is the oracle; every test green under the old tool needs a replacement that is green, and one that turns red when its subject breaks.

## Cutover

- Run the new system in shadow (real traffic, results compared, not served) until it meets the cutover bar.
- Keep the old system deployable as the fallback until the new one has run in production for the agreed period.
- The human decides cutover and closes each bug class; the agents report the evidence: parity trend, open fingerprints, rejected shortcuts.
