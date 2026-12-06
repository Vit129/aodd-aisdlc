# Context Compaction Rules

On-demand rule (excluded from auto-load). Read **before** running context compaction or preparing a manual compaction/handoff summary (built-in compaction passes cannot call file-read tools once started). Shared across all AI tools.

## Must Preserve

1. **Decisions & Rationale:** What was chosen, what was rejected, and *why* — so post-compact turns do not re-propose rejected options or undo settled choices.
2. **Structure & Summary:** Current architecture, layout, or distilled summary of the system/files being worked on.
3. **Current State & Exact Next Step:** Active branch, latest commit/PR, running background tasks or servers, and the single immediate next step (or pending user question).
4. **Constraints, Blockers & User Corrections:** Explicit scope boundaries, prohibitions, unresolved blockers, and any corrections the user gave in this session.
5. **Verified vs. Unverified:** Separate what was actually executed and passed (tests, builds, checks) from what has not yet been verified.
6. **Key File Paths & Symbols:** Exact paths and key symbol names needed to resume without re-scanning; do not paste full file contents.

## Drop

- Raw command logs, long terminal outputs, and verbose search dumps already summarized.
- Resolved trial-and-error steps and superseded drafts.
- Redundant tool chatter that no longer affects the current state.
