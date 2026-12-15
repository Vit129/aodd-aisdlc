# Industry Rules (161 Total)

`[source:github.com/nextlevelbuilder/ui-ux-pro-max-skill] (MIT)` — structure (Recommended Patterns / Style Priorities / Color Moods / Typography Personality / Key Effects / Anti-Patterns) and initial rule set derived from upstream's per-category reasoning data. Individual rules are expanded well beyond the raw source rows with additional rationale, accessibility notes, and mobile guidance not present in the source data.

Specialized design rules organized by 8 industry sectors.

- **Tech & SaaS** — Productivity, collaboration, data visualization. (Read `tech-saas.md`)
- **Finance** — Trust, security, data clarity, regulatory compliance. (Read `finance.md`)
- **Healthcare** — Accessibility, empathy, data privacy, patient-centric. (Read `healthcare.md`)
- **E-commerce** — Conversion, trust, browsability, checkout simplicity. (Read `ecommerce.md`)
- **Services** — Booking flows, provider trust, hospitality warmth vs. professional-services authority. (Read `services.md`)
- **Creative** — Portfolio storytelling, immersive media, creation-tool chrome. (Read `creative.md`)
- **Lifestyle** — Daily-use habit loops, personal/sensitive data, calm vs. gamified tone. (Read `lifestyle.md`)
- **Emerging Tech** — Web3, spatial computing, quantum, robotics, AI/chat, biotech/climate — credibility signaling for unfamiliar tech. (Read `emerging-tech.md`)

If a product type doesn't fit cleanly into one of these 8 hand-elaborated categories, `$CLAUDE_HOME/skills/uxui-designer/scripts/search.py` queries the same live upstream engine and CSV databases directly (`--domain product`, `--domain style`, `--domain color`, `--domain typography`, etc. — see its own `--help`). Cross-reference against that broader engine rather than duplicating it here; these files stay hand-elaborated prose for the 8 categories above, the engine in `uxui-designer/scripts/` + `uxui-designer/data/` is the one shared source of raw/live data.

## Rule Structure

Each industry includes:
- Recommended Patterns
- Style Priorities
- Color Moods
- Typography Personality
- Key Effects
- Anti-Patterns

## Quick Lookup

| File | Rules |
|------|-------|
| `tech-saas.md` | 20 rules |
| `finance.md` | 21 rules |
| `healthcare.md` | 20 rules |
| `ecommerce.md` | 20 rules |
| `services.md` | 20 rules |
| `creative.md` | 20 rules |
| `lifestyle.md` | 20 rules |
| `emerging-tech.md` | 20 rules |

## Usage

### Single Industry
```
Read: finance.md
Apply: All 21 rules to fintech product
```

### Cross-Industry Pattern
```
Combine: tech-saas.md + finance.md
Apply: To fintech SaaS (startup investing platform)
```

### Anti-Pattern Check
```
Review: [industry].md → Anti-Patterns section
Validate: Current design against known pitfalls
```
