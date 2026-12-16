# Mobile UI Testing — Mobilewright

Native and hybrid iOS/Android app tests with Mobilewright. `@mobilewright/test` extends the Playwright Test runner, so environment, fixtures, naming, tags, test shape and test independence follow `rules/playwright/pw-coding-standards.md` unchanged. This file holds only what differs on mobile.

## Stack

- Packages: `npm install --save-dev mobilewright @mobilewright/test` (Node 22.12+). New project: `npm init mobilewright@latest`.
- Device setup check: `npx mobilewright doctor`; list devices: `npx mobilewright devices`.
- Devices are driven by Mobilewright's own agent; no separate automation server. Android needs the JDK, the Android SDK and `ANDROID_HOME`; a real iPhone needs the device agent and a development provisioning profile.
- Set `DO_NOT_TRACK=1` in `.env.*` and CI: telemetry is on by default.
- Config: `mobilewright.config.ts` with one `project` per platform (`platform: 'ios'` + `bundleId`, `platform: 'android'` + the app package, `deviceName`). The same spec runs on both projects.

## Locators

The `screen` fixture replaces `page`; `tap()` replaces `click()`.

1. `screen.getByTestId('x')` — matches the iOS accessibility identifier, the Android resource-id, and the Flutter widget key (Flutter: debug build only). Naming: `rules/data-testid-mapping.md` § Mobile.
2. `getByRole('button', { name: L.key })`, then `getByLabel`, `getByPlaceholder`, `getByText` (labels from `Labels.ts`).
3. No XPath. `.nth()` / `.first()` only after a filter.

Waits: web-first assertions (`await expect(...).toBeVisible()`); no hard waits.

## Cross-platform Page Objects

- One Page class per screen for both platforms. Method names are identical on iOS and Android; never add an `Ios`/`Android` suffix.
- A platform difference lives inside the method (`testInfo.project.name`), never in a second class or a second spec.

## Layout and scripts

```
tests/mobile-testing/
├── tests-mobile/[system-kebab]/[feature-kebab]/[feature].spec.ts
├── pages/[system-kebab]/[feature-kebab]/[feature]Page.ts
├── helpers/[system-kebab]/[feature-kebab]/[feature]Helper.ts
├── fixtures/[system-kebab]/[feature-kebab]/[feature]Data.ts
└── fixtures/[system-kebab]/[feature-kebab]/[feature]Labels.ts
```

package.json scripts use the prefix `mobile` and `mobilewright.config.ts`, with the same naming pattern as `pw-coding-standards.md` § Hybrid Execution Strategy. cliMode runs `npx mobilewright test --reporter=line`; add a guiMode script only if the installed CLI offers a UI mode (`npx mobilewright test --help`).

## Data, mocks and evidence

- Seed and clean up through API helpers (`tests/api-testing/helpers/`) or the DB helper, then verify on the screen. DB checks use a Node helper, as on web.
- No network interception or trace exists yet. Test against the real service; when a dependency must be faked, fake it in the backend's test environment or behind an app build flag, never by patching the device.
- Failure evidence: screenshot on failure and video on failure (set in the config); HTML report with `--reporter html`, opened with `npx mobilewright show-report`.
- No visual diff yet: assert on elements and text.
