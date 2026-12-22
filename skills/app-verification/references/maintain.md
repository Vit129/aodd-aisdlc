# Maintain a verify-<app> skill

A feature map goes stale when the app changes. This pass checks the map against both the source and the running app.

**Edit scope:** only the verification skill's own folder. When the map and the app disagree, either the map is old (fix the map) or the app is broken (report it and leave the map alone). Never rewrite the map to hide a broken feature.

1. **Find the skill.** Several candidates: ask which one. None: go to `create.md`.
2. **Index:** every feature file is listed once, and every listed file exists.
3. **Source:** for each feature file, read the code behind it and note what no longer matches, with `file:line`. Check recent commits for user-facing features the map lacks.
4. **Live run, even when the source looks fine:** drive every feature at least once.
   - Run doctor before the first drive and again after any failed drive.
   - After a failure, return to a known state before continuing.
   - Re-run every harness fix live before keeping it.
   - A feature counts as `unreachable` only with the missing condition and the route that was tried.
5. **Sort the results:** wrong description → fix the map. The app works but the harness cannot drive it → fix the harness. The app is broken → report a bug through `debug`.
6. **Finish with one outcome:** `clean` (all covered, nothing to change), `changed` (one set of proven corrections) or `blocked` (what stopped it). State which features were not driven.
