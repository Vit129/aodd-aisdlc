# XCTest — macOS Swift Testing

Write XCTest unit/integration tests for macOS Swift packages and app targets.
Covers Swift 6 concurrency, @Observable model testing, async/await tests,
and which tool tests what in a terminal-style app.

---

## Layer Boundary — which tool tests what

| What | Tool |
|------|------|
| Pure logic: algorithms, parsers, policies, codecs | **XCTest / Swift Testing** (`swift test`) |
| `@Observable` model state + transitions | **XCTest / Swift Testing** |
| Source guards (a pattern must or must not appear in the sources) | **XCTest / Swift Testing** reading the files, so CI stays one `swift test` |
| IPC / daemon protocol end-to-end | **XCTest** integration test that starts the built daemon and talks to it |
| Terminal output of a CLI or shell session (pty) | a pty test: `microsoft/tui-test` (pre-1.0) or Python `pexpect` |
| UI regression / window interactions (accessibility ids, shortcuts) | **XCUITest** via `xcodebuild test` (needs an Xcode UI-test target; SwiftPM alone cannot host one). Keep these few |

Rule: a real window → XCUITest; terminal text only → a pty test; everything else → `swift test`.

---

## Reference

| Task | Load |
|------|------|
| Swift 6 concurrency in tests, @MainActor, async/await | § Swift 6 Test Patterns below |

---

## Where Tests Live

```
Tests/
  AppCoreTests/        # AppCore package — pure logic
  TerminalKitTests/ # TerminalKit package — terminal engine
  AppIPCTests/         # IPC codec, framing
  MyAppTests/         # App-layer models (needs @testable import MyApp)
```

Add a new target in `Package.swift` when the directory doesn't exist yet.

---

## Testability Rule for MyApp Models

`MyApp` is a GUI app target. `@Observable` models declared `private` inside
a source file **cannot** be reached by `@testable import MyApp`.

Fix before writing the test — pick one:

1. **Promote to `internal`** (drop `private`) — enough for `@testable import`
2. **Extract to a package** (`AppDomain`, `AppUI`) — preferred for models
   that grow beyond one screen
3. **Test via the public caller** — only when the model is thin and the caller
   is already covered

Do not write tests that require making a type `public` just to reach it.

---

## Swift 6 Test Patterns

Naming: a Swift method name cannot hold `[TC-xxxx][LAYER-KIND]`; a test tied to a scenario puts both in the method name without brackets (`testTC0001FEUTRebuildRowsEmpty`). The examples below are untied helpers.

Read this section before writing tests against `@MainActor`
or `@Observable` types:

```swift
// @MainActor model → @MainActor test class
@MainActor
final class PaletteModelTests: XCTestCase {
    func testRebuildRowsEmpty() {
        let model = PaletteModel(actions: [], recentIDs: [], mode: .normal)
        XCTAssertTrue(model.rows.isEmpty)
    }
}

// async test
func testFileScanPopulatesEntries() async throws {
    let model = PaletteModel(actions: [], recentIDs: [], mode: .normal)
    model.startFileScan()
    // wait on the condition, never a fixed sleep
    let filled = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in !model.cachedFileEntries.entries.isEmpty }, object: nil)
    await fulfillment(of: [filled], timeout: 2)
    XCTAssertFalse(model.cachedFileEntries.entries.isEmpty)
}
```

---

## Anti-Patterns

| Anti-pattern | Fix |
|---|---|
| Mocking `@Observable` with a protocol | Don't — pass real lightweight instances |
| `DispatchQueue.main.async` in test to "wait" | Await the work itself, or an `XCTestExpectation` / `XCTNSPredicateExpectation`; never a fixed `Task.sleep` |
| Testing `private` type without promoting it | Promote to `internal` first |
| One giant test covering multiple behaviors | One assertion per `func test…` |
| Asserting on UI layout / frame sizes | Test model state, not view geometry |
| `XCTAssert` with no message on non-obvious condition | Add `— "reason"` param |
| Shared mutable state between test methods | Each test creates its own instance |

---

## Minimal Runnable Check 

Every non-trivial logic change ships with ONE test that fails without the change:

```swift
// Good — fails if the policy ever removes the cap
func testDelayCapsAt1Second() {
    XCTAssertEqual(DaemonReconnectPolicy.delay(forAttempt: 999), 1.0, accuracy: 0.001)
}
```

No frameworks, no fixtures, no mocks — just the thing that breaks if the logic breaks.

---

## Running

```bash
swift test                                        # full suite
swift test --list-tests                           # inspect exact Module.Class names
swift test --filter AppCoreTests.PaletteModelTests # multi-target filter (Module.ClassName)
```

Run the UI tests separately with `xcodebuild test`; daemon integration tests need a built daemon binary.
