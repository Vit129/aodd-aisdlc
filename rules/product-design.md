# Living Docs Convention (`PRODUCT` / `DESIGN` / `PROJECT_STRUCTURE` / `ARCHITECTURE`)

## Contents

- [What each file is](#what-each-file-is)
- [DESIGN.md format](#designmd-format)
- [Cross-linking and progressive split](#cross-linking-and-progressive-split)
- [Same file everywhere, scale the content not the format](#same-file-everywhere-scale-the-content-not-the-format)
- [How skills use these files](#how-skills-use-these-files)
- [Authoring and Brownfield Sync](#authoring-and-brownfield-sync)
- [FigJam to Markdown Converter](#figjam-to-markdown-converter)
- [User Flow Generator — Mermaid from Requirements](#user-flow-generator--mermaid-from-requirements)

`PRODUCT.md` and `DESIGN.md` are optional per-project docs — genuinely not needed where there is no product vision or UI (a backend-only CLI tool has neither). `PROJECT_STRUCTURE.md` and `ARCHITECTURE.md` belong in **every project**, small or large — only their *content* scales with project size. `README.md` is the short front door (summary, setup, run commands, and links to these four living docs).

| File | Role | Answers |
|---|---|---|
| **PRODUCT.md** | PO | "what are we building, for whom, why, and how success is measured" |
| **DESIGN.md** | UX/UI | "what should it look/feel like, and which `.html` mock/artifact backs it" |
| **PROJECT_STRUCTURE.md** | Dev + QA Map | "where files, modules, role-to-path guards, entry points, and tests live" |
| **ARCHITECTURE.md** | Architect + Dev + QA | "how it works, constraints, domain language, testing invariants, and decisions" |

Four root living docs, one per role — not more. Do not create a separate glossary or testing markdown file; fold those sections into their owning doc below.

## What each file is

- **PRODUCT.md** — Product Context: vision, target users, core problems, scope (`In` / `Out` / `Non-Goals`), success metrics (`Baseline -> Target`), business numbers table (prices, caps, rates — cited by screens and tests without repeating values), and **business/user-facing domain terms**.
- **DESIGN.md** — Design Language (UI projects only): design direction, tokens (colors, typography, spacing), layout rules, components, copy/unit conventions, avoid-list, UI surface/screen terms, and a compact screen index linking to attached `.html` prototypes, design artifacts, or screenshots (never maintain a separate ASCII screenflow markdown file). Format: § DESIGN.md format.
- **PROJECT_STRUCTURE.md** — Project Map: fenced folder tree, Module Inventory (for multi-module repos), `## Role to path` (single source for architecture guards), `## Structure deviations`, entry points (`make start` / composition root), and test locations + run commands (`Unit`, `Integration`, `E2E`, `Guards`).
- **ARCHITECTURE.md** — System Architecture: constraints, stack decisions (dated entries with rejected alternatives / YAGNI), data/persistence model (computed vs persisted, retention), communication flows, security boundaries, `## Domain Language` (system/technical terms with `_Avoid_` synonyms), `## Testing & Invariants` (per-layer test strategy, critical edge cases/recovery, mock boundaries, NFR budgets), and `## Decisions & ADRs` index.

### Domain terminology tie-breaker

Each term has one canonical definition owner; other docs reference the term without redefining it:
- Business rule or user-facing mode -> `PRODUCT.md`
- UI surface, screen, or copy convention -> `DESIGN.md`
- System boundary, technical concept, or `_Avoid_` rule -> `ARCHITECTURE.md`

> **Not the same file as** the feature's working spec, `$AODD_PLANS/<feature>/plan-<feature>.md`, which holds active requirements and provisional findings during a feature run before durable facts sync into the root living docs.

## DESIGN.md format

UI projects write `DESIGN.md` in Google's open DESIGN.md format (spec in the GitHub repository `google-labs-code/design.md`): YAML design tokens plus prose that says why and when to use them. A project without a graphical UI keeps plain prose.

- **Tokens:** front matter with `version: alpha`, `name`, `colors`, `typography`, `rounded`, `spacing`, and `components` for each text and background pair that matters. Components reference tokens (`"{colors.primary}"`), never raw values. List a token group the project does not use under `omitted`.
- **Sections:** `## Overview`, `## Colors`, `## Typography`, `## Layout`, `## Elevation & Depth`, `## Shapes`, `## Motion & Micro-interaction`, `## Voice & Content Strategy`, `## Components`, `## Do's and Don'ts`. Leave out what does not apply and keep this order.
- **Our own sections come last:** `## Screens` (screen terms and the index with mock, screenshot and approval evidence). The format keeps unknown headings. Copy and unit conventions go in Voice & Content Strategy, the avoid-list in Do's and Don'ts.
- **One source for values:** the YAML tokens. Generate the code's tokens file from them where an export exists (`export --format css-tailwind`, `json-tailwind` or `dtcg`); elsewhere (for example SwiftUI) change both in the same commit. In an existing project whose code already owns the tokens, that file stays the source and the YAML copies it.
- **Existing `DESIGN.md`:** convert it when its tokens next change, with values read from the code. Do not convert a project only for the format.
- **Contrast:** when converting or reviewing `DESIGN.md` color tokens, measure rendered foreground/background contrast (including selected states and dark mode) against a 4.5:1 threshold and add a test that fails before the fix and passes after.
- **Lint:** `npx @google/design.md lint DESIGN.md` (needs Node and the npm registry). When and how to read it: `skills/ai-sdlc/references/ui-check.md`.

## Cross-linking and progressive split

Cross-link the root docs so every reader can navigate in one hop: `README.md` links to all four; `PRODUCT.md` links to `DESIGN.md` and `ARCHITECTURE.md`; `DESIGN.md` links to `PRODUCT.md` and `PROJECT_STRUCTURE.md`; `PROJECT_STRUCTURE.md` and `ARCHITECTURE.md` link mutually; `ARCHITECTURE.md` indexes `docs/adr/`.

Keep `docs/` empty on day one and split out of root only when a project outgrows an overview:
- **ADRs (`docs/adr/NNNN-title.md`):** individual, dated, immutable records created only when all three hold: hard to reverse, surprising without context, and a real trade-off existed; indexed in `ARCHITECTURE.md`.
- **API / DB specs (`docs/api/openapi.yaml`, `docs/<database>.md`):** split only when full endpoint schemas or multi-table migrations become too detailed for `ARCHITECTURE.md`, which links to them instead of duplicating schemas.
- **Feature plans (`$AODD_PLANS/<feature>/<feature>-architecture.md`):** active design plans live next to `ai-sdlc-task-progress.md` outside root docs until Phase 2/5 syncs durable facts.

## Same file everywhere, scale the content not the format

Every project gets `PROJECT_STRUCTURE.md` and `ARCHITECTURE.md` — small or large, script or full app. What scales with size is how much goes in them, not whether they exist (matching Phase 2 design sizing).

- **Trivial project** (single-file script, one-off CLI, config repo): `PROJECT_STRUCTURE.md` can be a 5-line tree + test command, and `ARCHITECTURE.md` one bullet ("stdlib `argparse`, no framework needed") — still real committed files at root.
- **Real project** (long-lived, multi-feature, AI-maintained): both grow into the full living docs above with guards, invariants, and dated decision entries.

For a real stack or interface choice with genuine trade-offs, design deep modules with a small interface and clear seam before recording the decision in `ARCHITECTURE.md`.

## How skills use these files

- Phase 2 (`skills/ai-sdlc/phases/phase2-architect-design.md`) reads `PRODUCT.md` and `PROJECT_STRUCTURE.md` before designing, updates `ARCHITECTURE.md`, `PROJECT_STRUCTURE.md`, and `DESIGN.md` (with `.html`/artifact mock evidence), and resolves domain terms into their owning doc.
- UI work (`skills/ai-sdlc/references/ui-check.md`) reads `DESIGN.md` first (skip regenerating existing tokens) and `PRODUCT.md` for audience/use cases.

### Reading Priority for Agents & Devs

1. **Locate code and tests:** read `PROJECT_STRUCTURE.md` for folder layout, role mapping, entry points, and test commands.
2. **Understand boundaries, terms, and QA rules:** read `ARCHITECTURE.md` for constraints, domain language (`_Avoid_`), data flows, and testing invariants before coding or writing tests.
3. **Check scope and UI system:** read `PRODUCT.md` for PO scope/metrics and `DESIGN.md` for tokens, layout, and attached `.html`/artifact prototypes.

## Authoring and Brownfield Sync

Write from verified repo evidence (`package.json`/manifests, routes, config, tests) — never invent vision, tokens, or stack versions. If a section has no real data yet, write one plain factual sentence instead of placeholders.

- Keep docs concrete and scannable: name the mechanism, file, or number instead of filler prose or generic wrap-ups, and cut any sentence that could appear unchanged in another project's docs.

When existing code lacks or outgrew its docs (**Brownfield / Reverse Sync**):
1. **Pass 1 (Read code first):** inspect manifests for exact versions, routes/handlers for flows, and test suites for guards/invariants; flag ambiguities as `Open Questions` instead of guessing.
2. **Pass 2 (Sync structure & front door):** update `PROJECT_STRUCTURE.md` and `README.md` last so paths, entry points, and commands match reality.

---

## FigJam to Markdown Converter

Convert plain text pasted from FigJam boards into structured requirements markdown.

### Input
`#figjam [PREFIX] {Pasted_Text_from_FigJam}`

**How to copy from FigJam:**
1. Select all elements on the FigJam board (Cmd+A)
2. Copy (Cmd+C) — gets plain text of sticky notes, text boxes, tables
3. Paste in chat with the prefix (if any)

### Process
1. Parse text structure: Headers (`:`, `::`, short lines), Lists (`-`, `•`, numbers), Tables (aligned columns/tabs), Flows (numbered sequences).
2. Infer sections: "Goal" → Goal, "Requirement" → Requirement, "Persona/User/Role" → Persona, Numbered flows → Steps.
3. Structure as markdown with appropriate headers.

### Output
- Location: Ask user where to save if not obvious from project structure.
- Naming: With PREFIX: `{Prefix}-Requirement.md` | No PREFIX: `{InferredName}-Requirement.md` (Example: `#figjam Login {paste...}` → `Login-Requirement.md`).
- Must end with:
  ```markdown
  ## 📌 Source
  > Converted from FigJam board (copy-paste method)
  > Date: {YYYY-MM-DD HH:mm}
  ```

---

## User Flow Generator — Mermaid from Requirements

Generate clean Mermaid flowcharts from user requirements.

### Command
`gen user flow {name}` + paste requirement text → direct analysis

### Rules & Formatting
- **Mermaid Nodes:** `id([start])` Start/End | `id[action]` Process | `id{decision?}` Decision | `id[/input/]` Input
- **Status Emoji:** ✅ Success | ❌ Error | ⚠️ Warning | 🔄 Retry
- **Design rules:** Happy path first (error branches split separately), Decisions phrased as questions `{has access?}`, Short labels (no `<br/>`), 5-20 nodes per diagram (use subgraph if > 20), No dead ends (every path reaches End).

### Output Template
```markdown
📊 User Flow: {Feature} {Title}

```mermaid
flowchart LR
    Start([Start]) --> Step1[Main step]
    Step1 --> Cond{Condition?}
    Cond -->|Yes| Ok[Success]
    Cond -->|No| Err[❌ Error]
    Ok --> End([End])
    Err --> End
```

💡 Export: FigJam Plugin "Mermaid to FigJam"
```
