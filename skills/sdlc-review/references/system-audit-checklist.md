# System and Workflow Audit Checklist

Read-only audit checklist for multi-repo agent setups, hooks, sync scripts, scheduled jobs, and trust boundaries.

## 1. Evidence discipline
- [ ] Tag every finding as `tested`, `read in code`, or `not checked`.
- [ ] Re-verify every claim against the real file, log, or command output before reporting.
- [ ] Take counts and line numbers from the same command output or file read.
- [ ] List explicitly every component, host, or path that was not examined.

## 2. Guards and hooks
- [ ] Check fail-open vs fail-closed behavior when the binary or script is missing, and whether anything alerts on it.
- [ ] Verify hook matchers against the real tool names each runtime emits (check a real transcript, not docs).
- [ ] Check exemption logic: matched by exact program/argument vs unsafe substring matching.
- [ ] Test for bypasses via interpreters (`python -c`, `node -e`), copied binaries, redirects, or subshells.
- [ ] Compare docs claiming "deny" or "block" against code that only advises or logs.

## 3. Network exposure
- [ ] Inspect listening sockets and bind addresses (`0.0.0.0` vs loopback).
- [ ] Verify `Host`/`Origin` checks are not treated as authentication; check peer address or a token.
- [ ] Check host firewall state for any exposed ports.
- [ ] Verify write endpoints are not reachable without authentication.
- [ ] Confirm remote transports require a token or mutual authentication.

## 4. Secrets and data boundaries
- [ ] Verify every writer into a store that gets committed or pushed passes one secret scan (a commit-time choke point beats per-writer guards).
- [ ] Check credential files for name-based detection and restrictive file permissions.
- [ ] Verify restricted or work-scope data stays out of personal stores; test skip-list expansion (`$HOME` vs `~`).
- [ ] Treat model-generated summaries auto-injected into later sessions as untrusted input.

## 5. Command and path injection
- [ ] Ensure caller-supplied values are quoted or passed as argv arrays before reaching a shell.
- [ ] Check branch and ref names for path traversal (`../`) and leading `-` option injection.
- [ ] Verify untrusted scripts from repo config do not run without a trust prompt.
- [ ] For browser panes, check `file:` and `javascript:` URLs, JS string escaping, and policy gating on cookie/storage access.

## 6. Persistence and concurrency
- [ ] Ensure read-modify-write runs under a lock keyed to the target file, not to the caller.
- [ ] Verify atomic replace (write to temp file, then rename) and unlock only after the write completes.
- [ ] Check SQLite journal mode and busy timeout settings.
- [ ] Ensure temp file names are unique per write to avoid collisions.

## 7. Git sync and auto-update
- [ ] Verify fetch/rebase before push, with conflict abort on failure.
- [ ] Check port-22 fallback when SSH port 22 is blocked.
- [ ] Confirm locks prevent concurrent sync or update runs.
- [ ] Ensure commit scope is limited by explicit path, not blanket staging.
- [ ] Verify auto-update only touches its own checkout by checking both `cwd` and remote.
- [ ] Check post-merge or auto-install runners detach from terminal (`SIGHUP`), coalesce events instead of dropping them, and write a pass/fail status.
- [ ] Verify version manifests match the artifact URL and checksum.

## 8. Scheduled jobs and daemons
- [ ] Check each job's last exit code and log output directly; never assume success.
- [ ] Look for swallowed errors where a failing step reports "passed" or writes `"ok"` after a failure.
- [ ] Inspect mtime-based freshness checks that go green despite a failed run.
- [ ] Verify timeouts escalate `SIGTERM` → `SIGKILL`.
- [ ] Check overlap guards, log size caps, and rate limits.
- [ ] Check for stale plists or job labels left behind.
- [ ] Audit destructive cleanup that treats a command error as "merged" or "safe".

## 9. Permissions and trust scope
- [ ] Audit trusted-workspace lists (home directory, work repos, `/tmp`) for overly broad scope.
- [ ] Review auto-approve modes and the conditions under which they activate.
- [ ] Check allow-lists for destructive commands or paths belonging to other scopes.

## 10. Docs vs reality
- [ ] Flag rules, maintenance docs, and comments naming retired schedulers, removed files, or old behavior.
- [ ] Check every doc claim about enforcement against the actual implementation.
- [ ] Verify documented CLI flags, paths, and defaults match the code.

## Report shape
- Findings ranked by severity, each with its evidence tag (`tested` / `read in code` / `not checked`) and `file:line`.
- A "Not checked" list naming unexamined areas.
- Fixes proposed but not applied (review is read-only).
