# Attack brief: product code

Question: where does this change break? Use on every changed product file, after the domain checklist.
The general list (bugs, risk, scale, missing tests, lean) is `rules/coding/review-report.md` step 2; this file adds
only what to attack and how to prove it.

## Attack

1. **The one safety fact.** Name what makes the change safe ("this only drops expired entries"), then try to make it
   false. Start here, not with a long list of maybes.
2. **Outside the diff.** Callers, stored data written by the old version, other processes reading the same bytes, a
   feature gate that no longer hides the feature.
3. **Local development.** A renamed env var, a moved port, a new manual step: does a fresh clone still run?
4. **Order and repetition.** Run it twice, stop it halfway, run two at once, make the dependency slow or absent.
5. **Hostile and odd input** at each trust boundary the diff touches.

**Prove it:** a failing test, script or command against the real code, in a temp dir. Give the command, what it
printed, and what the intent requires.

## Structure suggestions

Structure cannot fail a run, so list it under `Suggestions:`, never as a finding, at most three, each naming the
code that would disappear:

- a different shape that removes whole branches, flags or layers instead of moving them;
- a special case added to an unrelated flow, or feature logic in a shared path;
- a large file the change makes clearly harder to follow (`rules/coding.md` has the size limits).
