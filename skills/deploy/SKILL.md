---
name: deploy
description: >
  Check phase evidence before handing a feature to delivery-workflow for deployment. Use for "deploy", "ปล่อยงาน", or "ขึ้น production" after QA and code review. Delivery-workflow owns the delivery mechanics.
disable-model-invocation: true
---

# Deploy

`rules/ai-sdlc-workflow.md` takes precedence.

Check evidence in `$AODD_PLANS/<slug>/ai-sdlc-task-progress.md`, or the plan or final report for single-sitting work.
Use `skills/ai-sdlc/references/phase-skills.md`.

Check all three for the revision to deliver:

- `quality` passed with verification evidence.
- Where a review is required (`rules/coding.md` § 7): the latest `sdlc-review` has a Coverage line and no open 🔴 High or 🟡 Med finding.
- The path's applicable gates are explicitly approved and recorded.

If any check fails, stop. List what failed and which skill can produce the
missing evidence. Do not call `delivery-workflow`.

When all pass, call `skills/delivery-workflow/SKILL.md` for the authorized delivery
stages. A failed delivery gate stops publication. Record the actual delivery
outcome in the progress file.
