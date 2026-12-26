# data-testid Naming Convention

## Contents

- [Pattern](#pattern)
- [Type Abbreviation Table](#type-abbreviation-table)
- [Naming Rules](#naming-rules)
- [Shared Components](#shared-components)
- [Usage](#usage)
- [Mobile](#mobile)
- [Where to Set It](#where-to-set-it)
- [Screen States](#screen-states)

Naming rule for `data-testid` values used with `getByTestId` (Locator Priority #1). Applies whenever a new `data-testid` is being named — either by hand or when asking a dev to add one to a component.

Shared by web (`data-testid`) and mobile (accessibility identifier / resource-id, § Mobile). One
naming pattern across web and mobile keeps the same element type/context/screen legible in
either automation layer, instead of drifting into ad-hoc per-platform IDs.

## Pattern

```
data-testid = "{type-abbr}_{context+element-name}_{page-name}"
```

Examples:
```
btn_searchPermission_searchMapPermissionPage
txt_searchKeyword_searchMapPermissionPage
tbl_permissionMatrix_searchMapPermissionPage
chk_permView-0-adminPlant_searchMapPermissionPage
icn_deletePerm-0_searchMapPermissionPage
```

## Type Abbreviation Table

| Type | Use for | Rationale |
|------|---------|-----------|
| `btn` | Any button | clickable |
| `txt` | Text/email/password/search input | typeable |
| `cmb` | Dropdown/Select | pick from list |
| `mcmb` | Multi-select combobox | pick multiple from list |
| `chk` | Checkbox | tick/untick |
| `rdo` | Radio button | pick one of a group |
| `lbl` | Dynamic text that needs asserting | displays info |
| `tbl` | Table | displays data rows |
| `dlg` | Modal/Dialog/Popup | popup container |
| `nav` | Menu/Sidebar/Breadcrumb | navigation |
| `tst` | Toast/Notification | transient alert |
| `crd` | Card | container for one item |
| `lnk` | Clickable link | navigates to another page |
| `tab` | Tab | switches section |
| `icn` | Icon-only button (no text) | clickable, no label |
| `frm` | Form container | wraps form elements |

Pick the abbreviation by what the element does:
```
clickable            → btn, lnk, icn, tab
typeable/selectable   → txt, cmb, mcmb, chk, rdo
displays data         → lbl, tbl, crd
container             → dlg, nav, frm, tst
```

## Naming Rules

1. Three underscore-separated segments: `{type}_{context+element-name}_{page-name}`
2. Type abbreviation always comes first: `btn_submitOrder_bookListPage`
3. Context+element-name is camelCase: `searchPermission`; a dynamic element appends `-{index or id}` to it (`deleteRow-0`, rule 6). No `_` inside a segment
4. Page name is camelCase with a `Page` suffix: `searchMapPermissionPage`, `createNewUserPage`
5. If a name collides across sections, add context to disambiguate: `txt_billingEmail_checkoutPage` vs `txt_shippingEmail_checkoutPage`
6. Dynamic elements use an index/id placeholder: `btn_actionEditRow-{N}_{page}`, `chk_permView-{index}-{roleId}_{page}`
7. Keep it short but legible (for isolated component tests, the component name may replace `{page-name}`, e.g. `lbl_origin_flightCard`)

## Shared Components

Elements reused across every page of an app (toast, confirm dialog, nav sidebar, loading spinner, pagination) drop the `_{pageName}` suffix and use `_shared` instead:

```
tst_success_shared
dlg_confirm_shared
nav_sidebar_shared
```

Only elements that are genuinely app-wide (not just repeated on two pages) qualify — everything else keeps its page suffix.

## Usage

```typescript
await page.getByTestId('crd_flightResult-FL001_flightSearchPage')
  .getByRole('button', { name: L.btnSelectFlight })
  .click()
```

`getByTestId` scopes to the container/dynamic item, `getByRole` targets the specific control inside it — see `rules/playwright/pw-coding-standards.md` § Locators & Wait Rules.

## Mobile

Same pattern, set as the iOS `accessibilityIdentifier`, the Android resource-id, or the Flutter widget `Key` instead of `data-testid`; Mobilewright's `getByTestId` matches all three (`rules/playwright/mobile.md`):

```
{type-abbr}_{context+element-name}_{screen-name}
```

```typescript
await screen.getByTestId('btn_submitOrder_checkoutScreen').tap();
```

`{screen-name}` replaces `{page-name}` (mobile has screens, not pages) — same type abbreviations,
same segment order, same shared-component `_shared` suffix rule. Fallback order: `rules/playwright/mobile.md` § Locators.

## Where to Set It

| Platform | How |
|---|---|
| Web | `data-testid="btn_searchFlights_flightSearchPage"` |
| Android Compose | `Modifier.testTag("btn_searchFlights_flightSearchScreen")`, with `semantics { testTagsAsResourceId = true }` on the root container |
| iOS SwiftUI | `.accessibilityIdentifier("btn_searchFlights_flightSearchScreen")` |
| Flutter | `key: const Key('btn_searchFlights_flightSearchScreen')` |

Every button, input, list, list item, status, banner and dialog gets one when the component is written; decoration does not.
A list item uses a stable id and falls back to the index only when it has none. The same element has the same identifier on
Android and iOS. Identifiers are English, for tests only, and never used by styling or logic.

## Screen States

A screen that loads data handles four states, modelled as one typed value and not as separate flags:

| State | User sees | Identifier |
|---|---|---|
| Loading | skeleton or spinner, never a blank screen | `lbl_loading_{page}` |
| Success | the content | `crd_content_{page}` or the content's own |
| Empty | a message and what to do next | `lbl_emptyState_{page}` |
| Error | a message and a retry | `lbl_errorState_{page}` |

Empty and Error are different states: different text, different identifier.
