---
name: app-verification
description: >
  Prove a claim on the running app, and create or refresh a project's verify-<app> skill that drives it like a user. Use for "ลองใช้จริง", "พิสูจน์ว่าแก้แล้ว", "ขอหลักฐาน", "prove it works", "make a verify skill for this repo", "audit the verify skill". Not for writing test cases (test-scenario) or feature QA sign-off (quality).
---

# App verification

Passing tests show that the code does what the tests say. This skill shows that the real app does what the user needs.

| Request | Do |
|---|---|
| Prove or disprove one claim | § Prove a claim |
| The project has no `verify-*` skill | `references/create.md` |
| A `verify-*` skill exists and may be out of date | `references/maintain.md` |

Look for the project's own `verify-*` skill first and use it when it exists. Do not create one just to prove a single claim: offer it afterwards.

## Prove a claim

1. **Restate the claim so that it can fail:** condition, what is measured, threshold. "Cleaner" or "better" cannot be measured: ask for a claim that can.
2. **Pick the smallest real surface that could disprove it:** a page, a command, an HTTP call, a timing.
3. **Capture the baseline** on the old state (parent commit in a separate worktree, or the current broken case).
4. **Capture the changed state** with the same command, data and environment.
5. **Compare the raw output** and give exactly one verdict.

| Verdict | When |
|---|---|
| `VERIFIED` | the two runs differ in the predicted direction, reach the threshold, and nothing else explains it |
| `NOT VERIFIED` | no change, the wrong direction, or below the threshold |
| `INCONCLUSIVE` | no valid baseline, noisy numbers, a failed measurement, or the two environments differ |

Never soften `NOT VERIFIED`, and never report `INCONCLUSIVE` as a pass. For a speed claim, follow `skills/performance-testing/references/triage.md`.

```
<verdict>
Claim: <condition, measure, threshold>
Evidence: baseline=<...> changed=<...> threshold=<...> (<path or command>)
Reason: <one or two sentences, naming anything else that could explain the result>
```

## Rules for every run

- **Real path:** act as the user does (click, type, run the command). Internal setters and test-only endpoints prove nothing about the app.
- **Real data shape:** build inputs with the app's own code. A hand-written mock can agree with the bug it should catch.
- **Action and result:** capture both, plus the side effect (file written, row added, message sent).
- **Every way in:** when a feature has two routes to the same result (add and edit, menu and shortcut), drive each one. A test named after one route may use the other.
- **Readable proof:** open every screenshot before citing it. A page caught while loading or fading in proves nothing.
- **Safe modes are claims too:** check what a dry run or test mode really skips by watching files and network calls.
- **Isolation:** own port, own data folder, own browser profile. Never drive the instance the user is working in.
- **Cleanup:** stop only processes this run started, by PID. Keep the evidence and name its folder.
- **Secrets:** no credentials in commands, screenshots or saved output.

To drive a terminal app, read `references/drive-terminal.md`. For web, use `playwright-cli`; for macOS apps, `macos-swiftui`.
