# Changelog

All notable changes to aodd-aisdlc are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and it follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).
## [0.23.1] - 2026-12-26

### Documentation
- Keep project skills in one source that every agent links to (`6875b16`)

## [0.23.0] - 2026-12-26

### Added
- Add compact-guard PostToolUse advisory hook (`f2983d2`)
- Add automated bug triage runner and debug skill pointer (`59dc721`)
- Add memory mcp profiles to trim the listed tools (`9aee789`)
- Make the search guard auto by default (`89d397f`)

### Documentation
- Credit Matt Pocock's skills and 9arm-skills (#244) (`1993eeb`)

### Fixed
- Tell an already failing suite from a reproduced bug (`0e18854`)
- Let bug triage run with the default agent (`96503e0`)

## [0.22.2] - 2026-12-25

### Added
- Work from the last approval to a PR and a running preview (#242) (`edc4d88`)

### Fixed
- Settle what a failed release gate does to the version (#243) (`cb7389d`)

## [0.22.1] - 2026-12-25

### Added
- Require run evidence for PASS, a real app check, a same-fault search and fewer incident records (#241) (`1c79786`)

## [0.22.0] - 2026-12-25

### Changed
- Keep core logic and how-to, go from 31 skills to 20 (#238) (`a1ce129`) **BREAKING**

### Fixed
- Prune retired files from Antigravity homes (#239) (`55864c0`)

## [0.21.3] - 2026-12-24

### Fixed
- Let REA own its skill so installs stop reverting it (#237) (`32b6110`)

## [0.21.2] - 2026-12-24

### Added
- Slim skill catalog, optional rea, skill A/B eval (#236) (`869ca96`)

### Documentation
- Shrink what small tasks read and give conflicting rules one home (`dc6c6b5`)
- Repair release links and close single-sitting and review gaps (`3bc5a4b`)

### Fixed
- Close guard holes in safety-guard, secret-read-guard, auditor-readonly and done-gate (`e8e522c`)
- Check every pipe stage, secret globs, quoted branch names, done-gate test files (`1810f2e`)

## [0.21.1] - 2026-12-24

### Documentation
- Add lessons on worktree cleanup, fixtures behind defaults, and validator tests (#232) (`ba9210b`)
- Handle width-specific controls in multi-viewport specs (#233) (`83d7de2`)
- Review against the approved design, and make the DB schema checkable by column (#234) (`8e75d47`)

### Fixed
- Build the macOS release binaries on runners GitHub still offers (#230) (`2ac0386`)
- Stricter HTML check without false alarms, and a faster installer (#231) (`c1f5095`)

## [0.21.0] - 2026-12-22

### Added
- Add app-verification and reflect (#224) (`d32eefe`)
- Run every sdlc-review with one fresh reviewer and dev/QA attack briefs (#227) (`ff6758b`)

### Documentation
- Credit pstack as a source of the working rules (#222) (`43c5508`)
- Add seven rules adapted from pstack, with sources (#223) (`7c7aeb7`)
- Add eight working rules adapted from pstack (#225) (`d0a7abf`)
- Add environment check, BLOCKED result and symptom-fix review (#226) (`c45094c`)
- Name the sdlc-review reviewer in the delegation table (#228) (`a4e7acb`)
- Settle seven conflicting instructions and merge repeated rules (#229) (`03512aa`)

## [0.20.0] - 2026-12-21

### Changed
- Move example code out of files read on every change (#220) (`c1f620b`)

### Documentation
- Require full retest after merging origin/main into PR branch (`afe613c`)
- Add proof-by-run review step, decision trail and retro friction; fix auditor wording (#218) (`8e5fc94`)
- Resolve four contradicting workflow rules (#219) (`510986c`)

### Fixed
- Locate schedules dir when scripts dir is symlinked (`c40e112`)
- Copy the HTML checker into the Antigravity home (#221) (`c0cc247`)

## [0.19.0] - 2026-12-19

### Added
- Make rules/effort/models.json the one source for model and effort (`6d20884`)

### Documentation
- Say what a vendor model change requires and who chooses models (`e24e5d7`)

## [0.18.0] - 2026-12-19

### Added
- Resolve agy models from app selection and drop hardcoded names (`bf9ecc8`)

### Documentation
- Keep Neon at medium/high and route multi-file coding to Hydrogen medium/high (`60897ba`)
- Update test locations and CI commands (`0de7f61`)
- Adopt hybrid tier split for Phase 1 interview (`d5ae878`)
- Label small/low rows as small (testing / run command) (`6438bc7`)

### Fixed
- Keep the warn prefix on the missing agy/codex notice (`25cabc0`)
- Default small tier to medium unless explicit low is passed (`af1b7c6`)
- Keep app-selected effort for big tier with medium fallback (`57573c9`)
- Keep distinct versions separate and add shared contract fixture (`97e4bb5`)

## [0.17.3] - 2026-12-18

### Added
- Adopt lightweight behavioral guardrails across dev, QA, PO, UX, and delivery (#203) (`56b946d`)

## [0.17.2] - 2026-12-17

### Added
- Add negative/baseline trigger evals and per-skill rework tracking (#199) (`12d58a6`)

### Changed
- Retire gemini-prompting.md and fold universal guardrails into shared rules (#200) (`3f26b78`)

### Documentation
- Remove stale always-loaded claim in ai-sdlc-workflow.md (#201) (`2b1d5b0`)

### Fixed
- Skip appending @rules/ai-sdlc-workflow.md when excluded (#202) (`9fdfdbe`)

## [0.17.1] - 2026-12-17

### Added
- Trigger ai-sdlc and debug on intent, not exact phrases (#194) (`ade3270`)
- Narrow playwright-testing to hands-on test work; point full audits to security-audit (#195) (`b137dee`)
- Adopt 4-doc model with PROJECT_STRUCTURE.md and retire CONTEXT.md (#196) (`a209696`)
- Lessons from 2026-12-16 sessions (XCUITest layout, stale plan index, macOS staging check) (#198) (`e642a16`)

### Fixed
- Audit 2026-12-08 leftovers in agy write-scan, env path expansion, and relpath (#197) (`e91fee6`)

## [0.17.0] - 2026-12-16

### Added
- Graph and backlinks commands for the vault link graph (#190) (`e9b6832`)

### Documentation
- Consolidate Verification routing into single home (#191) (`1c5f3f7`)
- Define Gemini Neon/Hydrogen role mapping in agy.md (#192) (`5089979`)
- Team mode rule (single, fan-out, team; runner owns git) (#193) (`0b7b51d`)

## [0.16.0] - 2026-12-16

### Added
- Fail make check on retired rule wording; release re-reads changed rule files (#179) (`42ca68c`)
- Replace Robot Framework with Mobilewright for mobile tests (#180) (`2609969`) **BREAKING**
- Port-parity reference for rewrites and test-suite migrations (#181) (`3101e4e`)
- Add safety-guard mod and rea_check from the personal workspace (`a10ee91`)
- Shared notes and memory MCP server in aodd-hooks (#184) (`d12b8e3`)
- Ranked find (FTS5), semantic worker, MCP fallback (#185) (`18307ad`)
- Wiki, session search and project_search in Rust (#186) (`2997f93`)
- Build the session search index in Rust (memory session-index) (#187) (`f555896`)

### Fixed
- Drop rea_check.py and the personal author field (`f6887b6`)
- 11-role agy-reread consistency fixes, Phase 2 UI-first tightening, and typography/docs updates (#188) (`c06e18b`)
- Replace installed files instead of rewriting them in place (#189) (`10f2116`)

## [0.15.0] - 2026-12-15

### AI-SDLC
- Design-first UI, real-stack Phase 2, stricter Phase 5 and review (#166) (`a555a71`)
- Append-only Changes for scope changes after Gate 2 (#167) (`b96b9a7`)
- Tasks record which plan change they started from (#168) (`15b3617`)
- One source for test run and report rules (#170) (`38ec578`)
- Remove repeated rules, fix one conflict (#171) (`7a03b6f`)
- Second dedupe pass (#172) (`1994ac0`)
- Third dedupe pass (core, SKILL, phases 1-5) (#173) (`9133f74`)
- Dedupe, re-read fixes, QA mocks without HAR, squash default (#174) (`6a1e9de`)

### Fixed
- Resolve rule conflicts found by a full read of all skills and rules (#177) (`c8322bf`)

### done-gate
- Flag phantom PASS and UI edits without DESIGN.md (#169) (`3bdbcc6`)

## [0.14.2] - 2026-12-11

### Added
- Write one file per week instead of per month (`3ddc9bd`)

### Documentation
- Check the live-verify script before blaming delay (`08d1cde`)

## [0.14.1] - 2026-12-11

### Added
- Merge Phase 3 gates into one approval (`b0cc86f`)
- Add a phase Checkpoint for durable resume (`20e9a35`)

## [0.14.0] - 2026-12-09

### Fixed
- Deny secret file names across interpreters, subshells, redirects, and keychain lookups (`b9850ef`)
- Remind once when code files are edited without a progress file (`56d960f`)
- Address review findings on secret-read-guard and done-gate (`574da7a`)
- Scan unquoted heredocs and require non-flag arg for tee (`ae6d3df`)
- Keep heredoc bodies inside an outer quoted string (`309bd12`)
- Done-gate no-progress test passes on Linux CI (`39294c1`)
- A verified fix invokes incident itself instead of waiting to be asked (`740a28a`)

## [0.13.1] - 2026-12-08

### Added
- Every phase is invoked or skipped with a reason, and a feature closes with a retro (`c40e41d`)
- Route every bug through /debug instead of reading bug-hunt.md directly (`00296f8`)
- Every fixed bug gets an incident record, not only production failures (`0e9f51b`)
- Every non-cosmetic fix records its cause and fix in an incident record (`35d7d52`)
- List session-end lesson proposals at session start until they are filed (`e5b51bd`)

### Changed
- Remove the skill-capture nudge; a feature's Retro takes its place (`996281d`)

### Documentation
- Forbid unnecessary examples and personal/company names in shared rules (`b62b009`)
- Add a system and workflow audit checklist (`d9a7ca8`)

### Fixed
- Expand env vars in skip patterns (`6262b1b`)
- Require guard program for --show exemption (`d48d463`)
- Handle grep_search and multi_replace_file_content (`d40a217`)
- Scan top-level files under /memory-vault/ (`20fb7be`)
- Detach the install runner and coalesce merges instead of dropping them (`0d9c4d1`)
- Hook marker files keep a payload session_id inside their state dir (`34c235a`)
- Auditor read-only guard catches fd redirects, git -C and sh -c scripts (`2d6d6bd`)
- Rule guards scan the Rust hooks again; trim the one reminder over budget (`49046f6`)
- Audit diffs from the empty tree when the --since window starts at the root commit (`a662059`)
- A missing aodd-hooks binary is reported instead of silently disabling every guard (`8775fbb`)
- Secret-read-guard treats oauth-token files and MCP client configs as secret (`76726c1`)
- The injected session digest is labelled untrusted data; tests for the new secret names (`f9e1df9`)
- Auditor guard sees any git global option and shell options before -c; rulescan reads raw strings literally (`a74bcb4`)

## [0.13.0] - 2026-12-07

### Added
- Notify AI on human board-ui changes per project (#148) (`2dc9386`)

### Documentation
- Label external workspace scripts in README and housekeeping skill (#150) (`cdc0711`)
- Add bench R1/R1.5 lessons to coding and delegation rules (`06dddf6`)
- Merge bench R2-lite lessons into coding and delegation rules (`8dc3834`)
- Fold remaining bench R1-R1.5 gaps into existing rule lines (`0bb2e83`)

### Fixed
- Scope unchecked progress items to current project (#147) (`78dbfc7`)
- Keep default plans in done-gate, preserve UTF-8 in expand_env_path, align dev-qa-pattern and changelog (#151) (`bb17e54`)

## [0.12.4] - 2026-12-06

### Fixed
- Address M-10 compact timing and L-5 FE core/scope notes (`0090bba`)

## [0.12.3] - 2026-12-06

### Added
- Feat: installer prunes files the package no longer ships (manifest) (`8ab3c03`)

### Documentation
- Docs: overlap check and post-merge cleanup for parallel worktrees (`8537d90`)
- Docs: agy --model needs the full model id (`f6d2736`)
- Add cross-stack role analysis and guard guidance to dev-qa-pattern (`4b8ae09`)
- Add on-demand compact.md rule and exclude from auto-load (`5f5b1e5`)

### Fixed
- Avoid unresolved /compact slash-command token in rule link check (`9bf7326`)

## [0.12.2] - 2026-12-04

### Added
- Add 1-worktree-per-agent parallel teams and post-scenario bug-find loop (`65b3c1b`)
- Resolve primary repo in aodd-hooks and harden parallel team rules (`7826a1e`)

### Fixed
- Resolve PR #138 review findings for parallel worktree teams (`d741fa7`)

## [0.12.1] - 2026-12-03

### Added
- Add SessionStart and project-memory parity in Rust adapter (`c89ee7c`)

### Changed
- Retire dead Python twins and close hooks paths drift (`1d8f62a`)

### Fixed
- Locate aodd-hooks binary across cargo layouts in e2e tests (`64b31b3`)
- Forward vault env vars to hook commands and add markdown fallback (`a80bde4`)

## [0.12.0] - 2026-12-02

### Added
- Consolidate hooks in aodd-hooks (ops-model guard, agent-memory-guard, project-memory) (`3ee00e6`)
- Unified-memory naming, vault opt-in by env only, no-vault safety (`0e9a318`)

### Changed
- Rename agent-memory-guard to unified-memory-guard (`fc3dff0`)

### Documentation
- Update README and Antigravity guide for v0.12.0 (`3788d42`)

### Fixed
- Stop PreToolUse advice from aborting agy tool calls (#130) (`4b78df1`)
- Support Antigravity CLI file tool names (`6a55caa`)

## [0.11.0] - 2026-11-30

### Added
- Port core hooks to single aodd-hooks Rust binary with event dispatch (`11ca302`)
- Port check-agy-proposal and rea-check into aodd-hooks (`5ede778`)
- Port the Antigravity adapter to aodd-hooks agy <pre|post|stop> (`9c1d2c8`)
- Port agent-memory hooks to aodd-hooks memory subcommands (`341e8e1`)

### Changed
- Rename the agent-memory optional module to memory (`7be2e1b`)

### Documentation
- Describe the Rust aodd-hooks hooks, not the retired Python files (`febb749`)

### Fixed
- Repair rule links and parity env after Python hook retirement (`f1d0e7e`)
- Build aodd-hooks before make start (`4daad27`)

## [0.10.4] - 2026-11-30

### Fixed
- Count only tokens added within each month (`39d9e25`)

### playwright-testing
- Gotcha for a tracked generated report (`278f056`)

## [0.10.3] - 2026-11-29

### Fixed
- Name in-skill self-checks per domain, align closeout heading (`500f814`)

## [0.10.2] - 2026-11-29

### Fixed
- Run code review after Phase 5 verification (`e301343`)
- Avoid duplicated progress-rule sentence in Phase 5 (`6b77e13`)

## [0.10.1] - 2026-11-29

### Added
- Add standalone AI-SDLC phase skills (`93d8609`)
- Require mock approval and track phase status (`ad6fdf5`)

### Fixed
- Keep EnterPlanMode gate, show reuse verdicts at Gate 1, relax HTML check (`d314456`)
- Rename interview/review to sdlc-interview/sdlc-review (`99922da`)

## [0.10.0] - 2026-11-28

### Added
- Agy (Gemini) is the default cross-family auditor (`37de42b`)
- Replace 9arm skills with bug-hunt, incident-record, course-check (`1e5f0a7`)
- Add review-coverage guardrails for diff and PR reviews (`044f99b`)

### Documentation
- Name tiers, not models; per-tool tier mapping is customizable (`71364a8`)
- Agy tier mapping: big Carbon/Neon, middle Neon, small Hydrogen (`0caae83`)
- Default to regular merge commit instead of squash (`8a8386b`)
- Call per-project memory project memory ($AODD_MEMORY) (`de82888`)
- Point review-coverage at review-report.md instead of scrutinize (`ea3d841`)

### Fixed
- Use namespaced 9arm-skills:scrutinize and 9arm-skills:debug-mantra (`38b66a8`)

## [0.9.4] - 2026-11-22

### Documentation
- Name the gaps seen across repos in delivery-workflow (#99) (`4d5aed7`)
- Add layering principles, stack adapters and project-map template (`797eda2`)

### Fixed
- Reword guard-rules bullet that repeated the dev/QA example (`8135ede`)

## [0.9.3] - 2026-11-20

### Added
- Support additional 9arm companion skills (`b155127`)
- Add shared release workflow entrypoints (`2e828dc`)
- Release reviewed feature branches (`f97a0a8`)

### Fixed
- Collapse two repeats in the always-loaded AODD contract (#98) (`1fc7181`)
- Use upstream installer for 9arm skills (`d5b88c5`)

## [0.9.2] - 2026-11-20

### Fixed
- Preserve conditional Claude workflow routing (`2dca17c`)

## [0.9.1] - 2026-11-20

### Added
- Stop-time reindex in code-search-guard is opt-in (AODD_INDEX_ON_STOP=1) (#96) (`5f388c7`)

### Fixed
- Align agent workflow routing and setup (`9e5c810`)

## [0.9.0] - 2026-11-19

### Added
- Require a Prevention field so a repeated fix leaves a guard, not a note (`97af63c`)
- Make code search tool-neutral (project_search, optional backend, untracked index) (`0ffbc2a`)

### Documentation
- List open PR number and link in every report until merged (`25e47bc`)
- Propose model escalation by external signals (inactive) (`9d0dfa6`)

## [0.8.7] - 2026-11-17

### Documentation
- Say where the graph lives and where 9arm companion outputs go (`bcee64c`)
- Split Phase 1 artifact work by model tier (`36b7ec8`)
- Hooks advise, hard-safety set, install --check and pointer block (`e449f16`)

### Fixed
- Fail the release gate on any failing test and isolate the adapter test from DONE_GATE_* env (`4e58e1a`)
- Cut injected context in memory-recall, graphify-guard and delegation-nudge (`9849699`)
- Graphify-guard and coding-rules-gate advise once per session instead of denying (`0a991a3`)
- Dirty-branch-switch-guard advises; secret-read-guard, auditor-readonly and memory-write-scan narrowed to the hard-safety set (`5e23406`)
- Stop and nudge hooks note once per session and never block (`3e14454`)
- Agy adapter denies only the hard-safety set and relays advice as allow (`e6fe634`)
- Update installed Codex/agy on a non-terminal re-run, add --check, write a pointer block in project mode (`a11edc9`)
- Honour payload cwd in dirty-branch guard, close two secret-read false negatives, test the adapter CLI (`2e50bbc`)
- Inherit global hooks and separate audit infrastructure failures (`ac12e42`)

## [0.8.6] - 2026-11-16

### Fixed
- Order Phase 1 by whether the repo has code (`51f8a91`)

## [0.8.5] - 2026-11-16

### Fixed
- Skip generated graphify-out files (`caf016d`)

## [0.8.4] - 2026-11-16

### Fixed
- Skip Graphify on docs-only releases (`181344f`)

## [0.8.3] - 2026-11-16

### Fixed
- Plan big, brief middle, execute small (`1393f38`)

## [0.8.2] - 2026-11-15

### Fixed
- Require approval and evidence at gates (`357fc61`)

## [0.8.1] - 2026-11-13

### Added
- Require user approval and add subagent dispatch criteria (#58) (`5ada1af`)
- Run the audit only on request or for risky work (#59) (`42d23a1`)
- Shared effort ladder with per-vendor files (v0.8.0) (#64) (`106da5c`)
- Every change runs ai-sdlc with test+dev; bugs go through the debugging skill (`803165c`)
- Delegation-nudge reminds the main session to hand lookups to Haiku (`7c51ff2`)
- Delegation-nudge applies the same rule on Codex (sol/terra/luna) (`351c7f7`)
- DONE_GATE_ITEMS=0 turns off the done-gate open-items reminder (`e506b4f`)
- Make step-by-step workflow skills user-invoked so routing does not depend on description word matches (`0a2a0e9`)
- Add skill_trigger_eval to measure whether a model opens a skill from unseen phrasings (`2024006`)
- Split ai-sdlc Phase 1 grilling into grill-plan so the questioning does not rush toward the design it can see ahead (`ad5e964`)

### Changed
- Keep the commit-preparation rule in one place so the always-loaded rules stop paying for it three times (`ced9436`)
- Prune aodd.md sentences that restate another section or vendor file (`b7ac279`)
- Drop per-language checker list, move effort files to rules/effort/, remove duplicate rule sentences (`380ce23`)
- Split aodd.md into core + rules/aodd/{delegation,git-ops}, one home per rule, shrink always-loaded text (`e077633`)
- Make ai-sdlc-workflow.md the one always-loaded rule, delete aodd.md, rename rules/aodd/ to rules/ai-sdlc/ (`d5d669a`)
- Consolidate interview into an HTML plan ready for coding (`6e0e831`)

### Documentation
- Add ARCHITECTURE and CONTEXT per project structure standard (`719519c`)
- Close stdin when running codex exec from an agent (#63) (`8305598`)
- Require a clean tree after deploy and npm ci in deploy hooks (`e057b1d`)
- Pair with Cloudflare security-audit for full audits (`b93536a`)
- Require changelog, test server and the 9arm debugging plugin; docs-only takes skip (`1880650`)
- Verify the tag and GitHub release; flag tag-moving helpers as a gap (`58073c9`)
- Scope skill_trigger_eval to skills that must stay model-invoked; user-invoked is the first fix (`03c18fa`)

### Fixed
- Give throwaway test repos a git identity (#60) (`1f607a7`)
- Refresh Graphify before every commit and keep graph in the same commit (#65) (`f939820`)
- Done-gate repeats the same open-items list on every stop (`f3cf1af`)
- Stop after grill-plan hands back so the grilling never sees the phase that follows (`657abe4`)
- Say where skills/ resolves and keep the named workflow stops out of the no-micro-approval rule (`04de980`)
- Skill_trigger_eval no longer crashes on stream events whose message is a string (`f13d4bb`)
- Keep ai-sdlc, chief-of-staff and grill-plan model-invoked so the agent and other skills can reach them (`6b4541d`)
- Rewrite ai-sdlc, chief-of-staff and grill-plan descriptions around real phrasing and what is not their job (`ae4d40d`)
- Start every subagent and CLI agent run at low effort, announce it first, step up low to medium to high (`3cf6827`)
- Drop the vendor-switch step from the effort escalation in the vendor files (`8d01464`)
- Drop the vendor-switch step from the aodd.md effort ladder (`b532b3f`)
- Rename rules/effort/claude.md to claude-code.md so a case-insensitive filesystem does not load it as CLAUDE.md (`b5eed6d`)
- Skill-capture nudge no longer lists a shell $var or glob as a loaded skill (`c3cc693`)
- Delegation-nudge points at rules/ai-sdlc/delegation.md with the effort and announce rule; installer upgrades unguarded hook commands in place (`1145f23`)

### wip
- Project release profiles (unfinished, saved to unblock new worktrees) (#62) (`f0b37e7`)

## [0.7.0] - 2026-10-30

### Added
- Add reusable delivery workflow (`180a8a5`)
- Deploy the full AODD system into each repository with --project (`457cff9`)

## [0.6.2] - 2026-10-30

### Fixed
- Resolve release root from checkout (`bdf5c47`)

## [0.6.1] - 2026-10-30

### Added
- Add rea module so reverse engineering is one install away on every agent (`c7022dd`)
- Make REA core and add rea_check.py to check and update it (`9f0acfc`)
- Automate versioned releases (`6164012`)

### Changed
- Consolidate decoupled pattern into single dev-qa-pattern canonical file (`e6cb28c`)

### Documentation
- Add decoupled core-ui-translator pattern and QA architecture guard (`4bcc919`)
- Extend decoupled pattern with behavioral QA Playwright standards (`166b40f`)
- Update NOTICE with Antigravity co-author (`db228ea`)
- Define release deployment integrity (`edefc68`)

### Fixed
- Drop MultiEdit from verifier's disallowed tools (`9c14325`)
- Restore agy in the installer warning and README (`4686724`)
- Make release resume and bump idempotent (`ed931af`)
- Keep resume from starting a new release (`9540656`)
- Keep release resume from pushing unrelated main (`38dd283`)

## [0.6.0] - 2026-10-23

### Added
- Adopt ponytail v5 scope, review method and subagent rules (`9c4bf49`)

### Documentation
- Add design check, whole-repo audit, invariants in Phase 2 (`4806a02`)

## [0.5.0] - 2026-10-22

### Documentation
- Design subagents, living-docs sync, delivery gate (agy draft) (`01d9e24`)
- Keep role limits, scope subagents, one home for the release gate (`4e55ab1`)
- K6 NFRs from design, traceability at sign-off, terms after Gate 1 (`3eebd7d`)
- Pick the path by what changes, weigh it by a look at the code (`9253a41`)
- Give every path a QA side, not only dev (`690f85c`)

## [0.4.0] - 2026-10-22

### Added
- Resume unfinished work at session start, INDEX by script, read-before map (`cc7fb10`)
- Detect coding agents on the machine (`024d4da`)
- Inline the ponytail ladder and advisor tiering (`d0deae8`)

### Changed
- Drop the mattpocock-skills dependency (`220b015`)

### Documentation
- Once-guard every block path; gate plugin hooks on the project (`5c0c149`)
- Env switches also leak into installer subprocesses (`d870d72`)
- Relicense from MIT to Apache-2.0 (`2ff1b90`)
- Identity rewrite needs --replace-message for Co-authored-by trailers (`e3a4ba3`)
- Credit Claude as contributor (`533fe7e`)
- Remove --dry-run from install instructions (`43083e4`)
- List open PRs before a history rewrite (`86e78c7`)
- Say how to update in the Install section (`8577ecc`)
- Move audit, skill capture and Codex details to docs/ (`09a3ed4`)
- AODD stands for AI Orchestration Driven Development (`43e1bfa`)

### Fixed
- Ask for the medium audit once, not on every stop (`fe89504`)
- Antigravity adapter test clears AODD_NO_BACKUP before the install it checks (`192bc51`)
- Point workflow guide at the in-house handoff.md format (`506c7da`)
- Count typed slash commands; grep sub-command names when retiring (`c7ca74f`)

## [0.3.6] - 2026-10-21

### Added
- --no-backup / AODD_NO_BACKUP=1 opt-out for .aodd-bak files (`b6cce38`)

### Changed
- Install the ai-sdlc phase files under the skill, not under rules/ (`4fa3c1a`)

### Documentation
- Load workflow phases and playwright detail only when reached (`f26b6d2`)
- Point phase files at the file that now holds each referenced section (`9ada1d7`)
- Name the progress spec wherever a phase cites the Incremental Update Rule (`1bd4cea`)
- Link the hallmark sources by URL and check every skills/ link (`5ff5f14`)

### Fixed
- Audit Medium+ work per task, not per session (`dda2709`)
- Bake AODD_* from Claude settings env so launchd jobs use the real paths (`0996d06`)
- Keep the Phase 2 closing steps in the file that is always loaded (`c7239ad`)
- Load the Reuse-Table whenever it is mandatory, not only on reuse (`64d6fc7`)
- One trigger for the Reuse-Table, no dangling Step 0, Gate 1 by task size (`73f1c30`)

## [0.3.5] - 2026-10-17

### Documentation
- Verify each PR is merged before deleting its branch (`2b361fa`)

### Fixed
- Split the diff budget so a big new file cannot hide the edit; keep same-day audits as history (`bf5d121`)

## [0.3.4] - 2026-10-17

### Documentation
- Update AODD definition to AI Orchestrator Driven Development (`060a390`)
- Resolve paths via _aodd_paths, stash only the source to prove RED (`d11f558`)

### Fixed
- Resolve AODD_STATE through _aodd_paths so ${VAR} expands like the Python hooks (`ee4eb29`)

## [0.3.3] - 2026-10-17

### Fixed
- Expand $HOME in AODD_STATE (unexpanded settings env) (`1ca4dea`)
- Disambiguate audit session IDs, preserve diff stat, unify state and adapter hooks (`108c1ad`)

## [0.3.2] - 2026-10-17

### Added
- Split extra files into row and section chunks (`ecc7b26`)

### Documentation
- Unexpanded settings env; latest-report by name date (`384e618`)

### Fixed
- Expand $VARS and ~ in AODD_* env values (`b40072e`)
- Pick the audit by its date in the name, then mtime (`8b55da0`)

## [0.3.1] - 2026-10-17

### Added
- Multi-root memory, digest templates, report kinds, antigravity usage, work-log fallback (`0d6b80e`)

## [0.3.0] - 2026-10-17

### Added
- Add coding, product-design, gui, testing rules and link them from aodd/ai-sdlc (`077d5c4`)
- Add dev, QA, design, safety skills and the optional agent-memory module (`39f3d38`)
- Neutral guard hooks, work log and curator scripts (`16195f9`)
- Optional modules agent-memory and schedules (`f1e3c3a`)
- Add Antigravity adapter, installer, tests, and documentation (`7ef258a`)
- --agy runs install-agy.sh (Antigravity) (`db30138`)

### Documentation
- Drop remaining dated provenance (`3c59a84`)

### Fixed
- Back up AGENTS.md once, only when the aodd block changes it (`f444358`)
- Auto-install is opt-in (AODD_AUTO_INSTALL=1) (`e8ccdb3`)

## [0.2.0] - 2026-10-17

### Added
- Env layout, public API, agent-ops extension and optional post-merge hook (`426c60f`)

### Fixed
- Never copy scripts/git-hooks into the target home (`bdbb4c6`)
- Chmod only the files it copied, never the host's own hooks (`851e334`)
- Listing tags and stashes is a read (`d22884c`)

## [0.1.0] - 2026-10-16

### Added
- Initial release: AODD + ai-sdlc for Claude Code and Codex (`d75adf4`)
- Done-gate and skill-capture read Codex rollouts; auditor deny verified live (`bb16c85`)
