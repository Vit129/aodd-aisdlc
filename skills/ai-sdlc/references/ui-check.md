# UI check

Read for UI work in Phase 2 (before asking for Gate 1) and Phase 5. Look at the running screen, not only the code.

**Direction first.** `DESIGN.md`, existing tokens or a component library win: align to them and do not invent new ones.
With none, ask who uses the screen, what for, and how it should feel, then fix the tokens in one file before building screens.

| Check | Pass |
|---|---|
| Sizes | a screenshot at each end of the supported width range: no overflow, cut-off text or hidden action |
| Contrast (WCAG AA) | body text 4.5:1; text from 24px (or 18.7px bold), icons and control edges 3:1 |
| Touch targets | at least 44px, with nothing that works on hover only |
| Keyboard | every action reachable, visible focus ring, focus kept inside an open dialog and returned on close |
| Forms | a visible label on every field; errors next to the field and announced |
| States | loading, empty, error and success each shown (`rules/data-testid-mapping.md` § Screen States) |
| Real content | long names, large numbers, Thai or other tall scripts, dark mode when supported |
| Motion | short, and off under `prefers-reduced-motion` |
| Zoom | page zoom is never disabled |
| Consistency | colors, spacing and type come from the tokens; no one-off values |

**Generic look:** a centered hero, three equal icon cards and a call-to-action band, or cards inside cards, usually means nobody made a design decision. Report it as a finding.

Report findings with severity, file and line, and one concrete fix each. This check does not edit files.
