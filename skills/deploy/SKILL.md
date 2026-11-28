---
name: deploy
description: >
  Check phase evidence before handing a feature to delivery-workflow for deployment. Use for "deploy", "ปล่อยงาน", or "ขึ้น production" after QA and code review. Delivery-workflow owns the delivery mechanics.
---

# Deploy

`rules/ai-sdlc-workflow.md` takes precedence.

Read `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md` first.
Use `skills/ai-sdlc/references/phase-skills.md`.

Check both for the revision to deliver:

- `quality` passed with verification evidence.
- The latest `review` is available, has a Coverage line, and has no open `severe` finding.

If any check fails, stop. List what failed and which skill can produce the
missing evidence. Do not call `delivery-workflow`.

When both pass, call `skills/delivery-workflow/SKILL.md` for the authorized delivery
stages. A failed delivery gate stops publication. Record the actual delivery
outcome in the progress file.
