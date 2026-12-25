# Frontend Code Review

Static code audit checklist for all frontend platforms.
Apply the checks for all platforms, then the ones for the platform in the diff.

## When to Use

- After implementing a feature (before PR)
- After AI generates code (verify quality)
- Sprint code review sessions

## Checklist — All Platforms

### Architecture
- [ ] Clean Architecture layers respected: presentation → domain → data
- [ ] No business logic in UI components/views
- [ ] State management follows platform pattern (see below)
- [ ] No circular dependencies between modules

### UI States (Mandatory — `rules/data-testid-mapping.md` § Screen States)
- [ ] All 4 states handled: Loading, Success, Empty, Error
- [ ] Typed state model (sealed class / union type) — no boolean flags
- [ ] Error state has retry action
- [ ] Loading state shows skeleton/spinner — not blank screen

### Testability (Mandatory — `rules/data-testid-mapping.md`)
- [ ] All interactive elements have test identifiers
- [ ] Naming follows `rules/data-testid-mapping.md` (`btn_searchFlights_flightSearchPage`)
- [ ] Dynamic lists prefer item ID (`crd_flightResult-{id}_flightSearchPage`)
- [ ] Stable IDs used where available (fall back to `-{index}` only per `rules/data-testid-mapping.md`; never bare `item-0`)

### Error Handling
- [ ] Every API call has error handling — no silent failures
- [ ] User-friendly messages — no raw stack traces
- [ ] Error messages from constants/strings file — not hardcoded

### Environment Config
- [ ] Single AppConfig / config.ts access point
- [ ] No `import.meta.env` / `BuildConfig` / `Bundle.main` directly in components
- [ ] No secrets in code — CI/CD injection only

---

## Platform-Specific Checks

### React / Next.js
- [ ] Functional components only — no class components
- [ ] Hooks at top level — no conditional hooks
- [ ] No prop drilling >2 levels — use context or composition
- [ ] `useMemo`/`useCallback` only for measured performance issues
- [ ] Server Components default (Next.js) — `"use client"` only when needed
- [ ] No `useEffect` for data fetching in Server Components
- [ ] Images via `next/image`, fonts via `next/font`
- [ ] No barrel file imports — import directly from component file

### Android (Kotlin / Jetpack Compose)
- [ ] Composable functions: small, focused, reusable
- [ ] State hoisting: state up, events down
- [ ] `collectAsStateWithLifecycle()` for Flow → Compose state
- [ ] No blocking main thread — use `Dispatchers.IO` for network/DB
- [ ] Hilt DI: `@Inject`, `@HiltAndroidApp`, proper scoping
- [ ] Kotlin Serialization for JSON — not Gson
- [ ] `sealed class` for UI states — not data class with nullable fields

### iOS (Swift / SwiftUI)
- [ ] Focused views — >50 lines is a signal to extract sub-views by job (`rules/coding.md` §4)
- [ ] `@State` for local, `@StateObject` for owned VMs
- [ ] `@Observable` macro (iOS 17+) preferred over `ObservableObject`
- [ ] `async/await` for async operations — no completion handlers for new code
- [ ] `@MainActor` for UI updates
- [ ] No force unwrap `!` — use `guard let`, `if let`, `??`
- [ ] Keychain for sensitive data — not UserDefaults

### Flutter
- [ ] `const` constructors wherever possible
- [ ] `ListView.builder` for long lists — never `ListView(children: [...])`
- [ ] `final` over `var` — immutability by default
- [ ] State scoped to smallest widget tree possible
- [ ] `go_router` for navigation — named routes for deep linking
- [ ] `freezed` or `json_serializable` for models — not manual fromJson

---

## Pitfalls (verified)

- **Service worker cache-first for JS/CSS** serves a stale bundle → two React copies → "Invalid hook call" on a normal refresh. Use network-first for `script`/`style` requests and bump the cache name so the SW reinstalls.
- **Stale closure when saving several items in a row:** a handler that reads list state from the render snapshot keeps only the last items. Read store state at call time (`store.getState().<list>`) or use a functional updater `prev => ...`.
- **Client key ≠ server key** (`VITE_API_KEY` vs the backend secret) → 401 only in production. Align them before deploy and verify in a fresh browser profile (the old bundle stays cached).
- **Chart.js plugins:** register per chart (`plugins: [plugin]` / `plugins={[plugin]}`), not globally — global plugin ids collide.
- **iOS Safari modal:** lock `overflow` on both `document.documentElement` and `document.body` on mount, restore on unmount, or the page behind scrolls.
- **Mobile full-height drawer:** use `100dvh` (not `100vh`) and `flex-shrink: 0` on children so it can scroll on short screens; only block touch-move when `scrollHeight == clientHeight`.

---

## Severity Guide

Report as `rules/coding/review-report.md` says, with the extra header line `Platform: React / Android / iOS / Flutter`.

**Severity criteria specific to frontend:**

| Severity | Criteria |
|----------|----------|
| 🔴 High | Missing UI states, blocking main thread, no error handling, secrets in code |
| 🟡 Medium | Missing test IDs, suboptimal patterns, missing const |
| 🟢 Low | Naming nitpicks, missing comments, import order |
