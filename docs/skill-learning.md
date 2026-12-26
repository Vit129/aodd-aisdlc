# Skill learning: how an agent improves its own skills

Lessons live **inside skills**, not in a separate lessons file. A feature records
them in the `## Retro` of its progress file when it closes, then patches the governing skill. Other agents (Antigravity
`agy`, Codex) never patch their synced copies of a skill: they raise the same patch as an
`agy-proposal-*.md` in `$AODD_REPORTS/` and Claude decides. A proposal must carry the
evidence fields below; `aodd-hooks check-agy-proposal` auto-rejects one without them.

```
- **Project:** <project name>
- **Repo:** <path to a git repo>
- **What:** <the skill/rule file to change, under .claude/>
- **Analysis:** <root cause, why it belongs in a global skill; a verified defect need not have recurred (§ When to learn)>
- **Code:** <file:line of the cause>
- **Test:** <command + failing output before the fix>
- **Fix:** <what changed>
- **Verified:** <the same command re-run after the fix, passing; must differ from Test>
- **Prevention:** <the lint/test/type check that stops a repeat, or why there is none>
- **Commit:** <hash that exists in Repo>
- **Proposed change:** <diff or exact text>
```

Sources: Hermes Agent (background review, curator), Letta Skill Learning, Voyager, Agent
Workflow Memory (AWM), ExpeL, Reflexion, SkillWeaver, SICA, Anthropic skill-creator.

## When to learn

A rule written from one correction applies to every later task, so rules pile up and start to
contradict each other. Learn from evidence, not from every remark:

- **A correction fixes that task only.** It becomes a skill rule only when the user says so
  ("make it a rule", "ทำเป็นกฎ"), or when the same problem appears again on a second task (cite both).
- **Taste** (style, tone, length, look) never becomes a rule unless the user asks for one.
- **A verified defect** becomes a lesson at once: a `fix:` / `revert:` commit, or a failure found and fixed
  whose incident record names the cause. Propose the patch to the governing skill and apply it after the user approves.
- **A plainly wrong skill step** (a command that fails, a path that does not exist) is fixed when noticed.

A session-end reviewer may file what it saw as a `skill-proposal-*.md` in `$AODD_REPORTS/` (listed at the
workspace's session start until it is filed to `done/`); nothing is applied before the user approves. `/reflect` checks
those proposals and the current session together, and is the one place where they are decided.
Ordinary tool errors are normal work, not lessons.

## Fix it at the highest level that works

Text is the weakest guard: nothing fails when an agent skips it. For a repeated mistake, take the first level that works:

1. **Structure:** one owner per piece of state, one supported way per task, old ways deleted.
2. **Type, lint or CI check** whose error names what to use instead.
3. **Test** of the behavior.
4. **Rule or doc text**, only for judgment calls.

Prove a new check or test fails on the real past mistake before trusting it. Once a lint, test or blocking hook
enforces a written rule, delete the prose that says the same thing, keeping at most a pointer (an advisory hook
only reminds, so its rule stays). In a proposal's `Prevention`, name the level and why a higher one does not work.

## Where to write it (first rung that fits — Hermes order)

0. **Search for where the rule is already stated** (grep `rules/`, `skills/`, `docs/`). Edit it there; never add a second copy.
1. **A skill loaded this session** that covers the lesson: patch it, whoever wrote it.
2. **An existing class-level skill** (global `<claude-home>/skills/` or the project's
   own, § Project skills): add a step, a pitfall, or widen its trigger description.
3. **A support file under an existing skill**: `references/<topic>.md` (depth needed
   only sometimes; extend an existing topic file, never one file per incident),
   `scripts/<name>` (anything that should be run instead of retyped).
4. **A new skill**, only when nothing above fits. Project-specific → the project's
   own skill source (§ Project skills). Frontmatter: `name`, `description` (what the user would
   say to need it, Thai and English phrasing), `version: 0.1.0`,
   `origin: auto-captured`, `created: <today>`.

Aim for a few broad skills with references, not many narrow one-session skills.

## Project skills: one source, every agent links to it

A skill that only makes sense in one project (its domain, its app, parts adapted from another repo) stays in that
project. Write it once in `_skills/<name>/` at the project root; each agent's folder holds only a relative link to it:

```bash
mkdir -p .claude/skills .agents/skills
ln -s ../../_skills/<name> .claude/skills/<name>   # Claude Code
ln -s ../../_skills/<name> .agents/skills/<name>   # Antigravity (agy)
```

- **Edit only `_skills/`**, and commit the source and the links together. Link each skill, not the whole folder:
  `install.sh --project` puts its own skills in `.claude/skills/`.
- **agy does not read `.gemini/skills/`** in a project. For any other agent, link from the folder its documentation names.
- **Check it:** in a new session of each agent, ask for its available skills without letting it search files; the
  name must be listed. A file on disk is not proof that the agent loads it.
- **No symlinks** (some Windows checkouts): copy with a script that also has a `--check` mode, and run that check before merging.
- **Taking from another repo:** read it first, take only the parts the project lacks, adapt paths and rules to the project, keep
  its license file in the skill, and leave out its hooks, settings and `CLAUDE.md` unless the user asks for them.
- A project that already keeps skills elsewhere moves one when it is next edited, not all at once.

## How to write it

- **Verified only (Voyager, Letta, SkillWeaver):** write a step only after it worked here —
  a test, build or command passed, or the user confirmed. Include how to check it worked.
  If the skill ships a `scripts/check*`, run it after the patch and keep the patch only if it passes.
- **General, not this session (AWM):** replace concrete values with placeholders
  (`<branch>`, `{ticker}`), keep the rule, drop the story. No error transcripts.
- **Fix wrong rules in place (ExpeL edit/downvote):** if a skill's rule caused the
  mistake, rewrite or delete that rule; do not append a contradicting one below it.
- **Net lines:** a patch that adds lines removes or merges at least as many where possible.
- **Bump frontmatter:** `version` patch +1 and `last_improved: <today>`
  (`improvement_count` +1 if the skill has it).
- **Bounded (Reflexion):** a Pitfalls/Gotchas list keeps at most ~15 items; past that,
  merge related ones or drop the least useful instead of appending.
- **Triggerable (skill-creator):** a new or widened `description` names what the user
  would actually say (Thai and English) and what it is NOT for, so it fires on the right
  requests and not on near-misses.
- **Size:** keep `SKILL.md` under ~500 lines / 24k chars; move depth to `references/`.
- **Safety:** no secrets, tokens, customer data or company identifiers in a global
  skill; project- or employer-specific lessons go in that project's own skills.
- Tell the user in one line which skill changed, so they can revert it. Git history is
  the version archive (SICA): a patch that made things worse is reverted, not stacked on.

## Curation

Periodically (the `agent-ops` skill) list every skill with its last use and its `version`:
skills unused for a long time, and auto-captured skills (`origin: auto-captured`) nobody loads, are
candidates to archive (move to `skills/.archive/`, recoverable, never deleted); skills with overlapping
descriptions are candidates to merge. These are proposals for the CEO, each with the evidence that
prompted it. `pinned: true` in frontmatter exempts a skill.
