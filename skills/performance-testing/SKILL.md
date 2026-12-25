---
disable-model-invocation: true
name: performance-testing
description: >
  Use for load, stress, spike, soak, or performance tests, k6 scripts, response-time bottlenecks,
  benchmarks, and speedup checks ("ทำ load test", "ทดสอบ performance", "เขียน k6 script",
  "หา bottleneck", "เทียบ benchmark").
version: 2.0.0
---

# Performance Testing

Load and performance testing with K6 and Playwright — script, profile, triage bottlenecks, and gate in CI/CD.

## When to Load Each Reference

| User says | Load |
|-----------|------|
| "write k6 script", "load test API", "simulate users", "k6 thresholds", "run in CI", "k6 CI gate" | `references/k6-scripting.md` |
| "frontend performance", "Core Web Vitals", "LCP", "CLS", "playwright performance", "render performance" | `references/frontend-performance.md` |
| "find bottleneck", "high TTFB", "slow query", "database performance", "mobile performance", "analyze k6 results", "p95/p99", "benchmark", "speedup" | `references/triage.md` |

## Inline Process

1. **Define test scope** — Identify endpoints/flows to test. Include auth, search, file uploads — not just the "main" endpoint. Determine test type: Smoke, Load, Stress, Spike, or Soak.
2. **Write k6 script** — per `references/k6-scripting.md` § 1 Hard Standards (dynamic auth in `setup()`, ramping VUs, data from CSV/JSON).
3. **Add performance gates** — thresholds ARE the test (`references/k6-scripting.md`); k6 exits code 99 on failure.
4. **Run locally first** — Smoke test with 1-2 VUs to verify script works before scaling.
5. **Integrate into CI** — Configure pipeline with k6 step. Performance gates prevent regressions from reaching production.
6. **Analyze results** — Interpret p95/p99, error rate, throughput against the previous run or the SLA targets; numbers without a baseline are not a result.
7. **Report** — what was tested, thresholds, results against the baseline, and the bottleneck found.

For root-cause work beyond layer isolation, use `skills/ai-sdlc/references/bug-hunt.md`.

## Human-in-the-Loop Points

Confirm endpoints, SLA targets and server limits before writing scripts; after the first full run ask whether the result is acceptable, needs tuning, or needs investigation. For decision points, follow `rules/ai-sdlc-workflow.md` § Boss mode.
