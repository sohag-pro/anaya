# Shell and Overview implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build step 2 of the design system build order: the chrome and content components the Overview needs, the patterns that compose them, a rebuilt round-1 Overview as a gallery screen on desktop and phone, the performance gates that need a screen to run, and the backlog that step 1 left behind.

**Architecture:** The `@anaya/ui` package built in step 1 grows a shell (`AppShell`, `Sidebar`, `Toolbar`, `TabBar`, `ScrollEdge`, `Sheet`, `Menu`, `PageHeader`, `SearchField`), fourteen content components for the Overview (`Symbol`, `Dot`, `Badge`, `Separator`, `Section`, `List`, `ListRow`, `CheckCircle`, `Tile`, `Timeline`, `Carousel`, `ProgressBar`, `Meter`, `ProgressRing`, `StatusLabel`, `Link`) and eight domain patterns that compose them. The gallery grows a screen entry type (`defineScreen`) so one Overview entry renders the whole shell at desktop and phone sizes, with round-1 fictional data from `_shared/content.md` as the content brief. Every screen and component ships with a Playwright screenshot baseline, a blur-budget count and a bundle-size assertion, so the quality gates of §11 run end to end.

**Tech Stack:** Same floor as step 1 (Node 26, TypeScript 7.0.2, React 19.3.1, react-aria-components 1.23.0, Vite 8.4.2 with Lightning CSS 1.33.0, Vitest 5.1.2 browser mode with `@vitest/browser-playwright` 5.1.2, Playwright 1.65.2, vitest-browser-react 2.3.0, axe-core 4.14.1, svgo 4.1.0, Stylelint 18.2.0, oxlint 1.97.0). No new runtime dependency. Playwright's screenshot assertions (`toMatchScreenshot`) come from `@vitest/browser-playwright`, so the existing dev dependencies carry the visual regression gate.

**Spec:** `docs/design/design-system.md`, approved by the owner on 2026-12-08. This plan implements build order step 2 (§14). The content brief is `docs/design/mockups/round-1/_shared/content.md`, used verbatim. The round-1 Liquid Glass reference is `docs/design/mockups/round-1/option-b-glass.html`; it is reference only, and no CSS is copied from it.

## Global Constraints

- Every visual value is a custom property with one home. Colors, shadows and gradients live only in `tokens/ref.css`, `tokens/system.css` and `tokens/themes/` (§6.1 rule 1).
- Component stylesheets read only their own component tokens, private `--_` slots and system tokens, never `--ref-*`. They hold no literals except `0`, `1`, percentages, `1fr` and keywords such as `none`, `auto`, `inherit`, `transparent` and `currentColor` (§6.1 rules 1 and 2).
- Component tokens are declared on `:root` in `tokens/components/<name>.css`. Variants map component tokens into `--_` slots, and base rules read only slots (§6.1 rules 3 and 4, §6.2).
- The CSS entry declares `@layer reset, tokens, base, layout, components, themes;` once. No CSS sits outside a layer (§6.4).
- Component contract (§6.6): root class `a-<name>`, parts `a-<name>-<part>`; variant, size and tone as `data-variant`, `data-size` and `data-tone`; states only from React Aria data attributes or ARIA; typed unions and no `className` or `style` props; an exported `options` object; a gallery entry; one tokens file.
- Only `@anaya/ui` imports `react-aria-components`, and `@anaya/ui` never imports Inertia (§3, §4.3).
- Logical properties and units only: `inline-size`, `margin-inline`, `inset-inline-start` (§10).
- Type, spacing, control heights and icon sizes are in rem. `--hit-min` stays in px, so a smaller text size never shrinks touch targets (§5.7, §10).
- Size classes: compact below 700px, medium 700 to 1099px, regular from 1100px. On touch screens (`pointer: coarse`) type, control heights and hit sizes use the compact values at every width, while layout values follow width only (§9.1).
- Contrast: text at least 4.5:1, UI parts and focus rings at least 3:1, on every material and the backdrop, in both appearances (§10).
- Focus ring: 3px solid `--accent-ink`, offset 2px. Targets at least 24 by 24px, and 44 by 44px in compact (§10).
- Browsers: the current and previous major versions of Safari (macOS and iOS), Chrome, Edge and Firefox (§3). Lightning CSS targets come from the browserslist query already set in Task 1 of step 1.
- Fictional data only. Plain module names (§5.12). Sentence case, verbs on buttons, no exclamation marks.
- No Apple fonts, symbols, logos or other assets. Icons come from the round-1 set plus the step-2 additions in Task 6 (§5.10).
- Every dependency allows an open-source release (§3).
- One logical change per commit, in Conventional Commits style. Docs use plain sentences, sentence-case headings and no em dashes (`CLAUDE.md`).
- **Tinted and secondary buttons sit on glass only** (rulings R18 and R25). Gallery entries that render them on the backdrop place them inside a `Card`.
- **Patterns** are the only place in the step-2 tree that compose more than one component. They still may not hold CSS, `className` or `style` (§6.5), and they live in `packages/ui/gallery/patterns/` for step 2; §8.1 moves them to `resources/js/patterns/` at step 4.
- **Screen gallery entries** render under one `AppShell`. Multiple `AppShell`s on one page are forbidden: the shell sets root `data-*` attributes and keyboard handlers, and two copies produce an undefined cascade.
- **Blur budget (§5.3):** at most 16 blurred surfaces in view at once. Every screen gallery entry asserts this.
- **Live updates (§9.5):** only live dots animate; progress changes announce through one polite region throttled to 10 s per source; lists never reorder under pointer or keyboard focus.

## Review Focus

1. **Scroll with floating chrome.** Content scrolls under the toolbar, sidebar and tab bar; the scroll-edge gradient appears after the first pixel of scroll and disappears exactly at the top. A browser-zoomed desktop scrolling by a fraction of a pixel still updates the gradient. Pinned by `ScrollEdge.test.tsx` and the integration test in `AppShell.test.tsx`.
2. **Phone keyboard open.** On a 390 by 844 viewport, a `visualViewport.resize` that shrinks the viewport by 300 px (keyboard open) must not leave the tab bar floating over the keyboard; the tab bar sits above `env(keyboard-inset-height, 0)` and shrinks the content by that amount. Pinned by `TabBar.test.tsx` with a stubbed `visualViewport`.
3. **Sheet focus trap and restore.** Opening a sheet moves focus into it; closing returns focus to the opener; Esc closes; a backdrop click closes on regular, and on compact it dismisses only the backdrop region below the sheet's drag handle. Pinned by `Sheet.test.tsx`.
4. **Menu keyboard model.** Arrow keys walk items with wrap; a typed character jumps to the next item whose label starts with it; Esc closes and returns focus; destructive items require a double-tap or an inline confirm. Pinned by `Menu.test.tsx`.
5. **Live region announcements.** A `ProgressBar` whose value changes more than once a second announces once through the shell's polite live region (§9.5). Pinned by `ProgressBar.test.tsx` with a timer, and by the `MissionRow.test.tsx` pattern test.

---

## Decisions this plan makes

The spec leaves these to the builder (§16), or they settle conflicts found while planning. The owner reviews them with this plan.

1. **Patterns live in `packages/ui/gallery/patterns/`** until step 4, when they move to `resources/js/patterns/` under the app. `packages/ui` exports no pattern, so the package stays design-system only (§8.1, §6.5). The gallery imports patterns directly; app code must not.
2. **`defineScreen` is a new helper** alongside `defineGallery`, exported from `@anaya/ui/gallery`. A screen entry has `name`, `render(viewport: 'regular' | 'compact')`, no `options` grid and no `onBackdrop` field, because every screen renders under an `AppShell` whose material already covers the backdrop. Compact uses the existing iframe mechanism; the entry page renders the regular view and an iframe for compact, side by side.
3. **Visual regression uses Playwright screenshots** through `@vitest/browser-playwright`'s `toMatchScreenshot`. Pixel-difference threshold 0.1 % per page, a 1 px anti-alias allowance. Baselines sit at `packages/ui/test/__screenshots__/<name>-<viewport>-<appearance>.png` and ship in git, so CI compares against them. The axes screenshotted: light and dark, blue and purple accents, regular (1280 × 800) and compact (390 × 844), Reduce transparency off and on, Increase contrast off and on. For each screen the plan runs the product of those axes; for each component entry the plan runs light and dark at the default accent only, to keep the baseline count linear in components.
4. **CSS bundle budget:** 60 kB raw and 12 kB gzipped, measured against `dist/gallery/assets/index-*.css`. Step 1 ships 36.15 kB / 7.64 kB; the budget holds 24 kB raw headroom for the step-2 components.
5. **Blur budget counter:** a test walks the rendered DOM and counts elements whose computed `backdrop-filter` is `blur(*)` with `*` greater than 0. Threshold 16 per screen. The count runs once per screen entry in Vitest and once per full gallery run; no runtime check.
6. **Sheet and Menu portal into the `AppShell` overlay host**, not `document.body`. `AppShell` renders two portal targets, `<div data-anaya-overlay="popover">` (menus, tooltips, popovers) and `<div data-anaya-overlay="modal">` (sheets, alerts), at the end of its root. Z-index comes from `--z-overlay` and `--z-modal`; portaling inside the shell preserves inherited `data-accent`, `data-text-size` and `color-scheme`.
7. **`ScrollEdge` is a self-contained component** with its own scroll listener, not a global. Each floating chrome piece (sidebar, toolbar, tab bar) composes one. `ScrollEdge` reads the scroll from its nearest scrollable ancestor, which is the shell's content area; the shell exposes it through context so a `ScrollEdge` placed inside it finds the right container.
8. **Mission `StepTrack` is not shipped in step 2.** The round-2 Mission page in step 3 brings it. The Overview uses `StatusLabel` alone to show mission stage, matching the round-1 Overview content.
9. **Icon additions**: step 1 shipped 38 glyphs. Step 2 adds `close` (an X at 24 × 24 on the icon grid). The existing `ellipsis` plays the role of `more` in round 1, so no new glyph is needed for the "More" button; `ellipsis` is used wherever the spec names a "more" affordance. The icon type union grows with the new glyph.
10. **The gallery's existing `App.tsx` chrome** (settings bar, component nav, iframe for compact) stays. The screen entries extend `entries.ts` with a `kind` discriminator so the component nav shows screens in a second group. `ComponentPage.tsx` branches: a `screen` entry renders through a new `ScreenPage.tsx` that places the entry under an `AppShell` with the round-1 selected item and the regular-and-compact iframe pair.
11. **The empty-label reject** from backlog M-3 ships as a non-empty branded string type (`type NonEmpty = string & { readonly brand: unique symbol }`) on `Button`'s `label`, plus a runtime `console.warn` in dev when a caller passes an empty string that typed as `string`. The gallery and tests never pass an empty label, so no caller breaks.
12. **`PlanSheet` is a pattern, not a component.** The round-1 content brief names one sheet (Plan for Add CSV export to invoices). Step 2 wraps it as a pattern `PlanSheet` under `patterns/`, built from `Sheet`, `List`, `ListRow` and `Button`. Later sheets add their own patterns.
13. **Row wrap rule.** Backlog ledger 178 asked `Row` to wrap when a row of actions does not fit. `Row` gets a `wrapAfter?: Gap` prop that keeps items whole and wraps the row only when `flex-wrap` triggers from a measured overflow; the mechanism is `min-inline-size: max-content` on each child plus `flex-wrap: wrap` on the row. The `CardHeader` wrap from the pre-merge fix stays as a specialized case.
14. **`Link` is a React Aria `Link`.** The `inline` variant inherits the parent's type and reads `--accent-ink` with an underline; the `standalone` variant reads `--type-callout` with no underline and renders in a Row with a `chevron-right` icon for "Show all".
15. **Screen content lives in `packages/ui/gallery/content/overview.ts`**, imported by the Overview screen and by every pattern test. One place holds the round-1 fictional data (dates, names, repository slugs, counts), typed by shape. Step 4 moves it to `resources/js/domain/`.
16. **Settings persistence stays out of scope.** The Overview screen reads settings through `applySettings`, as every other gallery page does. The server-rendered attributes of §14 step 4 are not implemented until the app exists.
17. **New system tokens for the shell.** Step 2 adds `--chrome-inset: var(--ref-space-8)` (regular) / `var(--ref-space-12)` (compact), `--chrome-gap: var(--ref-space-8)`, `--scroll-edge-height-toolbar: 64px`, `--scroll-edge-height-tab-bar: 132px`, `--scroll-edge-height-status: 96px`, `--live-throttle: 10000ms` (the §9.5 polite-region throttle). These are system tokens because they are roles shared across chrome pieces, not component knobs.
18. **New ref tokens.** Backlog ledger 89 asks the scale check for an allow-list. The allow-list is the exact unit set in `stylelint.config.mjs` `NON_PERCENT_UNITS`; the lint rewrites its test to assert any unit outside the set fails. No new ref values ship.
19. **Mission tones (§8.3).** `resources/js/domain/tones.ts` does not exist yet, so the Overview content file inlines the one needed mapping (Building → blue and live, Testing → teal and live, Waiting for you → orange) as a const object. Step 3 moves it to a domain module alongside the Mission page.
20. **Module registry stub (§8.2).** The Overview and Sidebar need a module list. Step 2 ships a minimal stub at `packages/ui/gallery/content/modules.ts` with id, UI name, icon name, hue, sidebar group, route and badge for the 17 modules of the round-1 brief. Step 4 moves it to `resources/js/domain/modules.ts` and wires it to the app. The Sidebar reads from it, so renaming a module in the stub takes effect in Sidebar, PageHeader and the Overview card headings.
21. **`AppShell` accepts a `density` prop** with values `'regular' | 'compact'`. The shell computes its default from a container query, but the `defineScreen` helper lets a screen force a density for testability. The compact iframe renders `AppShell` with `density="compact"` so a Vitest viewport at 1280 can still produce the compact screenshot.

## File structure

New files only (existing files that grow are listed in each task).

```
packages/ui/
  src/
    components/
      AppShell/        AppShell.tsx shell-context.ts app-shell.css AppShell.gallery.tsx AppShell.test.tsx
      Sidebar/         Sidebar.tsx SidebarGroup.tsx SidebarItem.tsx sidebar.css Sidebar.gallery.tsx Sidebar.test.tsx
      Toolbar/         Toolbar.tsx ToolbarGroup.tsx toolbar.css Toolbar.gallery.tsx Toolbar.test.tsx
      SearchField/     SearchField.tsx search-field.css SearchField.gallery.tsx SearchField.test.tsx
      TabBar/          TabBar.tsx Tab.tsx tab-bar.css TabBar.gallery.tsx TabBar.test.tsx
      ScrollEdge/      ScrollEdge.tsx scroll-edge.css ScrollEdge.gallery.tsx ScrollEdge.test.tsx
      PageHeader/      PageHeader.tsx page-header.css PageHeader.gallery.tsx PageHeader.test.tsx
      Sheet/           Sheet.tsx sheet.css Sheet.gallery.tsx Sheet.test.tsx
      Menu/            Menu.tsx MenuTrigger.tsx menu.css Menu.gallery.tsx Menu.test.tsx
      Link/            Link.tsx link.css Link.gallery.tsx Link.test.tsx
      Symbol/          Symbol.tsx symbol.css Symbol.gallery.tsx Symbol.test.tsx
      Dot/             Dot.tsx dot.css Dot.gallery.tsx Dot.test.tsx
      Badge/           Badge.tsx badge.css Badge.gallery.tsx Badge.test.tsx
      Separator/       Separator.tsx separator.css Separator.gallery.tsx Separator.test.tsx
      Section/         Section.tsx section.css Section.gallery.tsx Section.test.tsx
      List/            List.tsx ListRow.tsx list.css List.gallery.tsx List.test.tsx
      CheckCircle/     CheckCircle.tsx check-circle.css CheckCircle.gallery.tsx CheckCircle.test.tsx
      Tile/            Tile.tsx tile.css Tile.gallery.tsx Tile.test.tsx
      Timeline/        Timeline.tsx timeline.css Timeline.gallery.tsx Timeline.test.tsx
      Carousel/        Carousel.tsx carousel.css Carousel.gallery.tsx Carousel.test.tsx
      ProgressBar/     ProgressBar.tsx progress-bar.css ProgressBar.gallery.tsx ProgressBar.test.tsx
      Meter/           Meter.tsx meter.css Meter.gallery.tsx Meter.test.tsx
      ProgressRing/    ProgressRing.tsx progress-ring.css ProgressRing.gallery.tsx ProgressRing.test.tsx
      StatusLabel/     StatusLabel.tsx status-label.css StatusLabel.gallery.tsx StatusLabel.test.tsx
    tokens/components/ app-shell.css sidebar.css toolbar.css search-field.css tab-bar.css scroll-edge.css page-header.css sheet.css menu.css link.css symbol.css dot.css badge.css separator.css section.css list.css check-circle.css tile.css timeline.css carousel.css progress-bar.css meter.css progress-ring.css status-label.css
    live-region.ts     The polite live region host and the throttled announce()
    layout/gap.ts      gaps and Gap moved from Page.tsx (backlog 134)
  gallery/
    ScreenPage.tsx     Render a screen entry under an AppShell, with regular and compact
    screens.ts         defineScreen and screen typings
    patterns/          NeedsYouCard.tsx MissionRow.tsx UsageRings.tsx HomeTiles.tsx BudgetSummary.tsx TodayList.tsx ActivityList.tsx PlanSheet.tsx
    patterns/*.test.tsx One test file per pattern
    screens/overview.tsx The Overview screen entry (regular and compact)
    screens/overview.test.tsx axe, blur budget, visual regression
    content/overview.ts round-1 content.md as typed data
    content/modules.ts  module registry stub
  test/
    bundle-size.test.ts assert dist/gallery CSS size within budget
    blur-budget.ts      helper to count blurred surfaces in a rendered root
    probe-visualviewport.ts stub visualViewport for keyboard tests
  scripts/
    check-css-drift.mjs CSSOM compare for theme copies (backlog 111-113)
  src/icons/svg/close.svg
```

Every component appends its own CSS file, its tokens file and its export to `src/anaya-ui.css` and `src/index.ts`, in the order above. The CSS import order in `anaya-ui.css` grows by one section per phase, each block comment-labeled with its phase.

---

## Phase 1: Backlog cleanup

Six tasks that close the step-1 debt before the shell lands. Every task is reviewable alone and every one commits on green.

### Task 1: Lint hardening

Read first: §6.1, §6.4, §6.5, §11; final-review-report.md M-1 and the Step 2 rows of the deferred-minor triage.

**Files:**
- Modify: `tools/stylelint/anaya.mjs` (layered rule accepts only layered imports and a fixed layer name set; unit allow-list; first-arg check inside `var()` fallbacks), `stylelint.config.mjs` (add `tokens/components/*.css` fallback-first-arg rule), `.oxlintrc.json` (import-group fixtures), `tools/oxlint/fixtures/forbidden.tsx` (add `@anaya/ui/some-deep/thing` import, `@anaya/ui/src/anywhere` import), `tools/oxlint/fixtures/allowed.tsx` (unchanged)
- Test: `tools/stylelint/anaya.test.mjs` (new rows), `tools/oxlint/rules.test.mjs` (new rows)

**Interfaces:**
- Produces, in `tools/stylelint/anaya.mjs`:
  - `anaya/layered`: rejects any top-level `@import` whose value lacks a `layer(<name>)` call where `<name>` is one of `reset`, `tokens`, `base`, `layout`, `components`, `themes`; also rejects any `@layer` declaration whose name list includes a name outside that set.
  - `anaya/scale-literals` second argument: an allow-list of units (the `NON_PERCENT_UNITS` array already in the config) — any unit outside it inside a declaration value fails, so `2fr` and future unit names stop silently passing.
  - `anaya/fallback-first-arg`: for each `var(--foo, …)` declaration value, the first argument is a token declared in `importFrom`'s files. A typo (`var(--surace-radius, 22px)`) fails.

- [ ] **Step 1: Add the failing rows**

In `tools/stylelint/anaya.test.mjs`, add rows:

| File | Code | Expected rule |
|---|---|---|
| `src/anaya-ui.css` | `@import "./tokens/system.css";` (missing layer) | `anaya/layered` |
| `src/anaya-ui.css` | `@import "./tokens/system.css" layer(oops);` | `anaya/layered` |
| `src/anaya-ui.css` | `@layer reset, tokens, base, layout, components, themes, extras;` | `anaya/layered` |
| `src/components/X/x.css` | `@layer components { .a-x { grid-template-columns: 1fr 2fr; } }` | none |
| `src/components/X/x.css` | `@layer components { .a-x { grid-template-columns: 1px 2zz; } }` | `unit-disallowed-list` (through the allow-list) |
| `src/tokens/components/x.css` | `@layer tokens { :root { --x-radius: var(--radius-crontrol); } }` | `anaya/fallback-first-arg` |

In `tools/oxlint/rules.test.mjs`, add rows: `@anaya/ui/src/anywhere` is forbidden; `@anaya/ui/some-deep/thing` is forbidden; `@anaya/ui/styles.css` and `@anaya/ui/gallery` are allowed.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `npm run test:tools`
Expected: FAIL on the new rows.

- [ ] **Step 3: Implement the rules**

Extend `anaya/layered`'s walker to inspect each `@import` and `@layer` node. For imports, read the `atRule.params` and check that it ends with ` layer(<name>)` for a `<name>` in the set. Add `anaya/fallback-first-arg` as a new plugin: it uses `postcss-value-parser` to find every `var()` node and asserts its first argument is in the `importFrom` set, loaded in the plugin's `prepare`.

- [ ] **Step 4: Run the tests and the linter on the repository**

Run: `npm run test:tools && npm run lint`
Expected: PASS; no new warnings on the repository.

- [ ] **Design-system check:** the layered rule rejects any new `.css` file that joins `anaya-ui.css` without a `layer()` call; the fallback-first-arg rule rejects a typo in any component tokens file.

- [ ] **Step 5: Commit**

```bash
git add tools stylelint.config.mjs .oxlintrc.json
git commit -m "build(ui): harden Stylelint and oxlint for layered imports, units and fallbacks"
```

### Task 2: Test and gate hardening

Read first: §11 (contrast, propagation); final-review-report.md M-4, ledger lines 79, 111-113, 118, 121, 126, 127, 209.

**Files:**
- Create: `packages/ui/scripts/check-css-drift.mjs` (CSSOM compare for theme copies)
- Modify: `packages/ui/test/propagation.test.tsx` (completeness guard: at least one token per file; before-and-after sentinel guard), `packages/ui/test/contrast.test.ts` (inset-over-clear base; non-identity linear-light assertion; failure messages to 3 decimals; `closestPassing` lighter direction), `packages/ui/test/css.ts` (unchanged — only the sentinel-equals-natural check), `package.json` (`"css:drift": "node packages/ui/scripts/check-css-drift.mjs"`)
- Test: `tools/css-drift.test.mjs`

**Interfaces:**
- Produces `packages/ui/scripts/check-css-drift.mjs`: reads `src/tokens/themes/transparency.css`, `contrast.css` and `motion.css` through Vite's `?raw`, parses the three selector blocks (`:root[data-…]`, `@media (prefers-…)`, `@supports not (…)` if present), and asserts every declaration name and value in the attribute block appears byte-identical in the media block (and, where used, in the supports block). The script exits 1 on mismatch, naming the token.
- Produces, in `test/propagation.test.tsx`:
  - the completeness check reads one case per file minimum (`expect(declared.length, 'at least one token per file').toBeGreaterThan(0)`), the before-and-after guard asserts each unchanged match keeps its reading only when the sentinel changes at least one match.
- Produces, in `test/contrast.test.ts`:
  - `inset` bases include a copy composited over `clear` surfaces (so toolbar fields and search get checked); the hover pass adds the same; failure strings print ratios with `.toFixed(3)`.
  - `closestPassing(hex, 'lighter', passes)` is tested, with a direction that was unused in step 1.

- [ ] **Step 1: Write the failing tests**

In `test/contrast.test.ts`, add:

```ts
test('field-border reaches 3:1 over clear chrome (inset over clear)', () => {
  // The existing gate skips inset-over-clear; the toolbar renders fields on clear glass.
  // Expectation: this passes today, which the test pins.
});

test('closestPassing finds the darkest gray that passes 4.5 on white (lighter direction)', () => {
  const hex = closestPassing('#101010', 'lighter', (c) => contrastRatio(c, white) >= 4.5);
  // Rate pinned: at least 4.5 and below 4.6
});

test('failure messages carry three decimals', () => {
  // Expectation: a crafted failure prints '4.496', not '4.50'
});
```

In `test/propagation.test.tsx`, add a case that feeds the sentinel equal to the natural value and expects the before-and-after guard to fail.

Add `tools/css-drift.test.mjs`, a `node --test` suite that runs the drift script against the real themes directory, expects exit 0; mutates `transparency.css` to flip one hex and expects exit 1.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `npm run test:tools && npm test -w @anaya/ui`
Expected: FAIL on the new rows; the drift script does not exist.

- [ ] **Step 3: Implement the fixes**

- Add the inset-over-clear rows to `test/contrast.ts`'s surface builder.
- Add the lighter-direction branch and its test.
- Switch failure messages to three decimals.
- Add the empty-list guard and the before-and-after guard to `propagation.test.tsx`.
- Write `check-css-drift.mjs` using CSSOM-like parsing (regex is enough for the known structure: the three files have one `:root[data-*]` rule each and one or two companion rules).

- [ ] **Step 4: Run the tests and the gates**

Run: `npm run test:tools && npm test -w @anaya/ui && npm run css:drift`
Expected: PASS.

- [ ] **Design-system check:** every theme copy stays in lockstep, and the contrast gate covers the one glass combination that toolbar fields need.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/test packages/ui/scripts tools/css-drift.test.mjs package.json
git commit -m "test(ui): close the step 1 propagation, contrast and drift gaps"
```

### Task 3: Component API hygiene

Read first: §6.6; final-review-report.md M-3, M-6, ledger lines 134, 137 (Columns fragments), 155, 163, 165, 167, 187, 188.

**Files:**
- Create: `packages/ui/src/layout/gap.ts` (hosts `gaps` and `Gap`)
- Modify: `packages/ui/src/layout/Page.tsx` (re-export gap from `gap.ts`), `packages/ui/src/layout/Columns.tsx` (flatten fragments), `packages/ui/src/index.ts` (add the missing prop exports: `StackProps`, `RowProps`, `GridProps`, `IconProps`, `TextProps`, `SurfaceProps`, `ratios`, `Ratio`; stop re-exporting `gaps` from Page), `packages/ui/src/components/Button/Button.tsx` (empty-label reject: `NonEmpty` type, dev warning), `packages/ui/src/components/Card/Card.tsx` (give `as="div"` either `role="region"` or drop the label), `packages/ui/src/components/Card/CardHeader.tsx` (`subtitle` of `0` renders nothing; nested headers use unique ids), `packages/ui/src/components/Surface/Surface.tsx` (bare Surface padding follows `--surface-nest-inset`; one decision line in the comment), `packages/ui/test/types.check.tsx` (new `@ts-expect-error` rows), `packages/ui/test/gallery.test.tsx` (outline guard: `outline-style` stays `solid` on any Surface or Button, under any override)
- Test: `packages/ui/src/layout/layout.test.tsx` (Columns with a `<>` child), `packages/ui/src/components/Button/Button.test.tsx` (empty label is a type error; dev warning fires), `packages/ui/src/components/Card/Card.test.tsx` (`as="div"` is still named), `packages/ui/src/components/Surface/Surface.test.tsx` (bare Surface padding), `packages/ui/src/components/Card/Card.test.tsx` (CardHeader `subtitle={0}`, nested headers)

**Interfaces:**
- Produces in `src/layout/gap.ts`:
  - `gaps = ['2xs', 'xs', 'sm', 'md', 'lg', 'xl', '2xl', 'section', 'grid'] as const`, `type Gap`. `Page.tsx` imports from here; the public export moves to this module.
- Produces in `src/components/Button/Button.tsx`:
  - `type NonEmpty<T extends string> = T extends '' ? never : T`; the icon-only arm becomes `{ children?: undefined; icon: IconName; label: NonEmpty<string> }`. A dev-only `if (import.meta.env.DEV && label === '') console.warn(...)` catches a caller who widens through `string`.
- Produces in `src/components/Card/Card.tsx`: when `as="div"`, the root carries `role="region"` as well as the `aria-labelledby` the header sets. When `as="section"` or `as="article"` the role stays off, because a headed section is already a region.
- Produces in `src/components/Surface/Surface.tsx`: a comment above `.a-surface` naming the one-time axe blind spot (ledger 163) and pointing readers to the contrast gate; no code change beyond the owner-asked `padding` default of `0` (unchanged from step 1), with a note that the question is owner-deferred.

- [ ] **Step 1: Write the failing tests**

- `types.check.tsx`: `<Button icon="plus" label="" />` fails the type check; `<Card as="div" />` without a header still exports a `CardProps`.
- Button dev warning: with `import.meta.env.DEV` true, calling `<Button icon="plus" label={('' as string)} />` triggers one `console.warn` whose text matches `/label must not be empty/`.
- `Columns` with a `<>` fragment holding three `<div>`s produces three columns, not one.
- `Card as="div"` with a header passes axe and is reachable with `getByRole('region', { name: … })`.
- `CardHeader` with `subtitle={0}` renders no subtitle; two nested `CardHeader`s each have unique title ids, read back through `document.querySelectorAll('h2').map((h) => h.id)`.
- A surrogate Surface subclass that sets `outline: 2px solid red` under `forced-colors: active` is caught by a Vitest assertion: the gallery test imports a probe stylesheet via `<style data-test>` and expects `Surface` still shows a `CanvasText` outline.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui && npm run typecheck`
Expected: FAIL on every row.

- [ ] **Step 3: Implement the fixes**

- Move `gaps` and `Gap` to `layout/gap.ts`. Re-export from `index.ts` only.
- In `Columns.tsx`, flatten `Children.toArray(children)` before mapping. Preserve keys as they come.
- In `Button.tsx`, narrow the type and add the dev warning.
- In `Card.tsx`, add the `role="region"` branch for `as="div"`.
- In `CardHeader.tsx`, guard the subtitle render with `subtitle != null && subtitle !== ''` (a loose check so `0` renders nothing); generate a per-instance id with `useId()` if the context id is missing, so nested headers get their own.
- Add the Surface outline note.
- Export the missing prop types from `index.ts`.

- [ ] **Step 4: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every component now follows §6.6 and exposes its props type; the Columns gotcha is gone.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "fix(ui): tighten component APIs and surface the step 1 hygiene items"
```

### Task 4: Gallery hygiene

Read first: §6.7, §6.8, §12.6; final-review-report.md M-5, M-7, M-8, ledger lines 155, 197, 198, 220.

**Files:**
- Modify: `packages/ui/gallery/App.tsx` (axe in every mode: for each entry, under `appearance × reduceTransparency × increaseContrast × size`), `packages/ui/gallery/ComponentPage.tsx` (iframe border: send the regular variant without its own outer viewport border, so the compact iframe measures 390 exactly), `packages/ui/gallery/url.ts` (on round-trip, keep every key present; default stripping is write-time), `.github/workflows/ci.yml` (`cancel-in-progress` scoped to pull requests), `README.md` (one sentence: `@anaya/ui/styles.css` ships the built file after step 2; sketches import `dist/anaya-ui.css`), `packages/ui/package.json` (`exports.["./styles.css"]` points at the built artifact), `packages/ui/vite.config.ts` (a library build entry in parallel to the gallery entry; see Produces)
- Create: `packages/ui/src/components/Link/Link.tsx` + friends (lives here as a step 2 component used for Section's "Show all"; detailed in Task 7)

**Interfaces:**
- Produces a library build next to the gallery build:
  - `vite.config.ts` grows a second config entry (or the package's `build` script runs `vite build --config vite.lib.config.ts` after the gallery). The library build outputs `dist/anaya-ui.css` and copies `sprite.svg` next to it, so a sketch can `<link rel="stylesheet" href="…/dist/anaya-ui.css">` and `<svg><use href="…/dist/sprite.svg#plus"/>…`. The exports field points `./styles.css` at `./dist/anaya-ui.css`.
- Produces `AxeMatrix`, a helper in `test/a11y.ts`: `axeOverAxes(entry, async (render) => …)` runs the entry under each combination and asserts no violations.

- [ ] **Step 1: Write the failing tests**

- Extend `gallery.test.tsx`'s axe loop: for each entry, iterate the 2 × 2 × 2 × 2 combinations (appearance, reduce transparency, increase contrast, compact iframe); expect no violations. Use `applySettings` and `page.viewport`.
- A test asserts `iframe.getBoundingClientRect().width === 390` exactly, not 386 (ledger 197).
- A test loads `dist/anaya-ui.css` as text, asserts it has `light-dark(` and no `--lightningcss-` variables, and is under 60 kB (Decision 4; see Phase 4 for the formal budget).

- [ ] **Step 2: Run the tests and watch them fail**

Run: `npm test -w @anaya/ui`
Expected: FAIL on axe iteration and on iframe width.

- [ ] **Step 3: Implement the fixes**

- Adjust `ComponentPage.tsx` so the iframe's outer wrapper has no border and the Grid min width is 0.
- Add the library build entry; copy `src/icons/sprite.svg` into `dist/` with a Vite plugin or `fs.copyFile` in a post-build step.
- Scope `cancel-in-progress` in the workflow to `github.event_name == 'pull_request'`.
- Update `exports`, `README.md` and the §14 note in `docs/design/design-system.md` so sketches know the built file is now shipped (M-8 answer).

- [ ] **Step 4: Run the suite and the build**

Run: `npm test -w @anaya/ui && npm run build -w @anaya/ui`
Expected: PASS; `dist/anaya-ui.css` and `dist/sprite.svg` exist.

- [ ] **Design-system check:** every option combination passes axe and no setting is silently untested.

- [ ] **Step 5: Commit**

```bash
git add packages/ui docs/design/design-system.md README.md .github/workflows/ci.yml
git commit -m "fix(ui): run axe in every mode and ship a built stylesheet for sketches"
```

### Task 5: Hit-area spacing rule for neighbouring buttons

Read first: §10 (target size), §9.1 (compact metrics); final-review-report.md M-2.

**Files:**
- Modify: `packages/ui/src/layout/Row.tsx` (new `wrapAfter` option is in Task 10's shell task; for this task only: the `Row`'s `gap-xs` is forbidden for neighbouring buttons on compact, so `Row` grows a `controls?: boolean` flag that forces `gap="sm"` when `pointer: coarse` or compact), `packages/ui/src/components/Button/button.css` (hit area no longer grows into negative insets on the inline axis when the button sits inside a `controls` row), `packages/ui/src/tokens/components/button.css` (new token `--button-neighbour-inset` capped at the row's gap)
- Test: `packages/ui/src/components/Button/Button.test.tsx`

**Interfaces:**
- Produces, in `Row.tsx`: `interface RowProps { … controls?: boolean }`. When `controls` is true, the row sets `data-controls` and the token file maps `.a-row[data-controls]` to a minimum gap of `--gap-sm`.
- Produces, in `button.css`: when a button sits inside a `[data-controls]` row, its `--_hit` inline insets are clamped so `(gap - inline-inset × 2)` is never less than 0. Reading the row's gap from the parent is impossible in CSS, so this uses a new `--_neighbour-gap` slot the row sets through a custom property on itself: `.a-row[data-controls] { --_neighbour-gap: var(--row-gap); } .a-row[data-controls] > .a-button { --_neighbour-gap-inline: inline-size-based-safe-expression; }`. Specifically: `--_hit` keeps its block-axis value and gets its inline-axis value clamped by `min(0px, calc((var(--button-height-<s>) - var(--hit-min)) / 2), var(--_neighbour-gap, 0px) / 2 - .5px)`.

- [ ] **Step 1: Write the failing test**

In `Button.test.tsx`: render a `<Row controls><Button size="sm" />, <Button size="sm" /></Row>` at a 390 viewport. For each button, `elementFromPoint` at the midpoint of its block-axis, 0.5 px into the neighbour's visible edge, returns the near button, not the far one. Repeat with `pointer: coarse` emulated at 1280.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Button`
Expected: FAIL: overlap by 1 to 2 px today (M-2).

- [ ] **Step 3: Implement the fix**

Add the `--_neighbour-gap` plumbing. Row sets the token; Button clamps inline insets. The compact 44 × 44 target is kept block-wise by the hit area reaching into the row's cross-axis space; the inline axis is capped by the gap.

- [ ] **Step 4: Run the test and the design-system check**

Run: `npm test -w @anaya/ui -- src/components/Button && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** target spacing of §10 holds with neighbouring sm buttons in compact and under touch.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "fix(ui): keep neighbouring button hit areas from overlapping"
```

### Task 6: Icon additions

Read first: §5.10; Decision 9 of this plan.

**Files:**
- Create: `packages/ui/src/icons/svg/close.svg` (an outlined X at 24 × 24 on the grid, `stroke-linecap: round`, matching the step-1 set)
- Modify: `packages/ui/src/icons/sprite.svg`, `packages/ui/src/icons/names.ts` (generated by `npm run icons`)

- [ ] **Step 1: Write the failing test**

In `packages/ui/src/icons/Icon.test.tsx`, add `iconNames` now has 39 entries including `close`, and `<Icon name="close" />`'s `<use>` references `#close`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/icons && npm run typecheck`
Expected: FAIL.

- [ ] **Step 3: Author `close.svg`**

Two strokes, `d="M6 6l12 12 M18 6l-12 12"`, with the same `stroke-width` attribute as the rest of the set (set by the icon stylesheet, not the file).

- [ ] **Step 4: Rebuild the sprite and run the tests**

Run: `npm run icons -w @anaya/ui && npm test -w @anaya/ui && npm run icons:check`
Expected: PASS.

- [ ] **Design-system check:** `names.ts` is regenerated; `icons:check` enforces the sprite stays in step.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/src/icons
git commit -m "feat(ui): add the close icon for Sheet and Menu"
```

---

## Phase 2: Shell components

Nine components and `Link`, in dependency order. Each component follows the §6.6 contract. Each new stylesheet joins `anaya-ui.css` under a Phase 2 comment; each new token file joins the `tokens/components/` section.

### Task 7: Link

Read first: §7.2 (`Link`), §10 (focus), §5.5 (`--accent-ink`, `--text-link`).

**Files:**
- Create: `packages/ui/src/components/Link/Link.tsx`, `link.css`, `Link.gallery.tsx`; `packages/ui/src/tokens/components/link.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`, `packages/ui/test/types.check.tsx`
- Test: `packages/ui/src/components/Link/Link.test.tsx`

**Interfaces:**
- Consumes: `Icon` (Task 7 step 1), `Row` (step 1 layout).
- Produces `linkOptions = { variant: ['inline', 'standalone'] } as const` and `type LinkVariant`.
- Produces `LinkProps = Omit<AriaLinkProps, 'className' | 'style' | 'children'> & { variant?: LinkVariant; icon?: IconName; children: ReactNode }`. `href` and keyboard behaviour come from `react-aria-components`.
- Produces `Link(props)`: `<AriaLink className="a-link" data-variant>` holding `<Icon name={icon} />` if `icon` set and a `<span class="a-link-label">`. `standalone` renders `chevron-right` after the label, so a `Row gap="xs"` is unnecessary.
- Produces tokens: `--link-radius: var(--ref-radius-4)` (focus ring hugs the label), `--link-font-inline: inherit`, `--link-color-inline: var(--text-link)`, `--link-underline: 1px`, `--link-font-standalone: var(--type-callout)`, `--link-tracking-standalone: var(--type-callout-tracking)`, `--link-color-standalone: var(--accent-ink)`, `--link-gap: var(--gap-xs)`, `--link-icon-size: var(--icon-xs)`.

- [ ] **Step 1: Write the failing test**

- Default is `inline`: color equals `--text-link`, `text-decoration-line` is `underline`, `font-size` inherits.
- `variant="standalone"`: `font-size` is 12.5 px; `text-decoration-line` is `none`; a child `a-icon` is 13 px wide and sits inline-end.
- Keyboard focus: `tab` sets `data-focus-visible`, outline-style `solid` in `--accent-ink` with 2 px offset.
- `type-expect-error` on `<Link />` without children, and on an unknown `variant`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Link && npm run typecheck`
Expected: FAIL.

- [ ] **Step 3: Implement Link**

`react-aria-components` `Link` supports `href`, `onPress`, `isDisabled`. Render the icon only on the standalone variant. The stylesheet maps tokens to slots, as Button does.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the two variants read one token each; a propagation case per token lands in Task 13.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Link"
```

### Task 8: AppShell

Read first: §5.2, §9.1 (size classes), §9.2 (navigation), §9.4, §9.5 (live region), §10 (landmarks).

**Files:**
- Create: `packages/ui/src/components/AppShell/AppShell.tsx`, `shell-context.ts`, `app-shell.css`, `AppShell.gallery.tsx`; `packages/ui/src/tokens/components/app-shell.css`; `packages/ui/src/live-region.ts`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/AppShell/AppShell.test.tsx`

**Interfaces:**
- Produces `appShellOptions = { density: ['regular', 'compact'] } as const`, `type AppShellDensity`.
- Produces `AppShell({ density, sidebar, toolbar, tabBar, children }: { density?: AppShellDensity | 'auto'; sidebar?: ReactNode; toolbar?: ReactNode; tabBar?: ReactNode; children: ReactNode })`.
  - `auto` (default) reads the container's width through a container query on `.a-app-shell`.
  - Renders a `<div class="a-app-shell" data-density>` with four grid areas: `sidebar`, `toolbar`, `content`, `tab-bar`; overlay hosts `<div data-anaya-overlay="popover">` and `<div data-anaya-overlay="modular">` are appended at the end of the root.
  - Compact hides the sidebar area and shows the tab-bar area; regular hides the tab-bar area and shows the sidebar.
  - Exposes `ShellContext` ({ densityComputed: 'regular'|'compact'; overlayPopover: HTMLElement|null; overlayModal: HTMLElement|null; scrollRoot: HTMLElement|null; live: AnnounceFn }) through React context.
- Produces `live-region.ts`:
  - `createLiveRegion(root: HTMLElement): { announce: AnnounceFn; destroy: () => void }`: appends a `[aria-live="polite"][aria-atomic="true"]` host inside `root`, throttles announcements to one per source per `--live-throttle` (10 s), and returns `{ announce(source, message), destroy() }`.
- Produces tokens: `--app-shell-gap: var(--chrome-gap)`, `--app-shell-inset: var(--chrome-inset)`, `--app-shell-sidebar-inline-size: 216px`, `--app-shell-background: var(--backdrop)`, `--app-shell-color-scheme: light dark`.
- Produces context in `shell-context.ts`: `useShell()` throws when no `AppShell` ancestor exists.

- [ ] **Step 1: Write the failing test**

- Render `<AppShell sidebar={<div data-side>Side</div>} toolbar={<div data-tool>Top</div>}>Hello</AppShell>` at 1280 × 800. The root is a `div.a-app-shell`, `data-density="regular"`. The sidebar wrapper measures 216 px wide, insets 8 px, radius 18 (from `--radius-panel`). The toolbar wrapper is inline-end, 8 px inset. Two overlay hosts exist with the right `data-anaya-overlay` values.
- At 390 × 844, `data-density="compact"`. The sidebar area is not in the accessibility tree; the tab-bar wrapper is pinned bottom.
- `useShell()` outside the shell throws; inside, it returns the overlay elements, the computed density and an `announce` function.
- Review Focus 1: a scrollable child inside the content area (1200 px content in an 800 px viewport) scrolls under the toolbar. After `scrollTo(0, 50)` the shell's `scroll-root` has `scrollTop === 50`; a `ScrollEdge` placed inside it picks that up (Task 13 pins the gradient).
- Two `AppShell`s in one render throw a development error (`console.error` or a thrown error — pick one; this test asserts the error is reported).
- Review Focus 2: with a stubbed `visualViewport` (import `probe-visualviewport.ts`), setting `visualViewport.height` to 500 on a 390 × 844 viewport shrinks the tab bar container to sit above `env(keyboard-inset-height)`. Pin by measuring the tab bar's bottom in pixels.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/AppShell`
Expected: FAIL.

- [ ] **Step 3: Implement AppShell**

- `app-shell.css` uses `display: grid` with named areas. One set of areas for each `data-density`. The sidebar area uses `grid-column: sidebar` and `inset-inline-start: var(--app-shell-inset)`.
- The two overlay hosts live outside the grid, `position: fixed` at `inset: 0` with `pointer-events: none` by default; children set `pointer-events: auto`.
- The container query lives on the shell root. On a subtree where the width crosses 700 px, the computed density flips. Readers find the density through `ShellContext`, which reads the element's data attribute on mount and on resize.
- `live-region.ts` uses a `Map<source, lastTime>`; a repeat message within 10 s is replaced in-place in the DOM so screen readers treat it as one announcement.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the shell publishes its density through one source, and every chrome piece reads from it.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add AppShell with a live region and overlay hosts"
```

### Task 9: Sidebar, SidebarGroup, SidebarItem

Read first: §5.2, §5.4, §5.5 (selected row), §7.4, §9.1 (regular shell row), §9.2, round-1 content `_shared/content.md`.

**Files:**
- Create: `packages/ui/src/components/Sidebar/Sidebar.tsx`, `SidebarGroup.tsx`, `SidebarItem.tsx`, `sidebar.css`, `Sidebar.gallery.tsx`; `packages/ui/src/tokens/components/sidebar.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Sidebar/Sidebar.test.tsx`

**Interfaces:**
- Consumes: `surfaceRoot` (Task 9 step 1), `Icon`, `Link`, `Badge` (added in Phase 3 — this task writes the import; the Sidebar tests use `Badge` through a pattern-free local stand-in until Phase 3), `ShellContext`.
- Produces `Sidebar({ brand, items, currentItemId }: { brand: ReactNode; items: ReactNode; currentItemId: string })`. The brand slot takes a `Logo` from step 1 (R1 Peak) and the sidebar-toggle button; the items slot takes `SidebarGroup`s.
- Produces `SidebarGroup({ label, children }: { label?: string; children: ReactNode })`. A label of `undefined` renders no header and no separator; a `label` renders a `Text variant="footnote" color="secondary"` and a Separator above the group unless it is the first group.
- Produces `SidebarItem({ id, icon, label, badge, href, trailing }: { id: string; icon: IconName; label: string; badge?: ReactNode; href: string; trailing?: ReactNode })`. Renders an `a.a-sidebar-item` through RAC `Link`. `aria-current="page"` is set when `id === currentItemId` (read from Sidebar through context). Selected style per §5.5.
- Produces tokens: `--sidebar-inline-size: var(--app-shell-sidebar-inline-size)`, `--sidebar-inset: var(--app-shell-inset)`, `--sidebar-radius: var(--radius-panel)`, `--sidebar-padding-block: var(--ref-space-10)`, `--sidebar-padding-inline: var(--ref-space-8)`, `--sidebar-gap: var(--gap-xs)`, `--sidebar-group-gap: var(--gap-md)`, `--sidebar-group-label-color: var(--text-secondary)`, `--sidebar-item-radius: var(--radius-row)`, `--sidebar-item-padding-inline: var(--ref-space-8)`, `--sidebar-item-padding-block: var(--ref-space-6)`, `--sidebar-item-gap: var(--gap-xs)`, `--sidebar-item-min-block-size: 32px`, `--sidebar-item-color: var(--text-primary)`, `--sidebar-item-color-selected: var(--accent-ink)`, `--sidebar-item-bg-selected: var(--selection-fill)`, `--sidebar-item-icon-size: var(--icon-sm)`.

- [ ] **Step 1: Write the failing test**

- Shape: Sidebar is a `.a-surface.a-sidebar` with `data-material="clear"`, radius 18 px, inset 8 px (from `--app-shell-inset`), inline-size 216 px.
- Items: a `SidebarItem` is an `<a>` 32 px tall with the 10 px row radius; the hit area is at least 24 × 24; a focused item shows the focus ring.
- Selected: `currentItemId` matching the item sets `aria-current="page"` and a `--selection-fill` background; label color switches to `--accent-ink`. The gate from backlog Task 2 ensures accent ink on selection passes contrast.
- Group label: the first group has no header; the second group's label reads `Engineering` in `footnote` style and is preceded by one `Separator`.
- Badge: a `badge={<Badge>3</Badge>}` is pinned inline-end of the row.
- Review Focus 1 and 3: with `textSize: 'largest'` and a 24-character item label (`Engineering reviews`), the item wraps gracefully (not clipped); with a 120-character unbroken label, the sidebar keeps its inline-size and the text truncates.
- The brand slot holds the `Logo` component from step 1 and a sidebar-toggle `Button variant="glass"` with `icon="sidebar"` — assert both render and the toggle is 32 × 32.
- axe passes on an empty Sidebar (brand only) and on a full one.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Sidebar`
Expected: FAIL.

- [ ] **Step 3: Implement Sidebar**

- `Sidebar.tsx` composes `surfaceRoot('clear', 'a-sidebar')` on a `<nav>` element and provides a `SidebarContext` with `currentItemId`.
- `SidebarGroup.tsx` renders `label?` + `Separator` + an unordered-list-role `<ul role="list">` for its children (so a keyboard list movement is possible later with `aria-current` and `Home`/`End`, which `RAC`'s `ListBox` adds in step 3).
- `SidebarItem.tsx` uses RAC `Link` with `href`; sets `aria-current="page"` based on context; renders Icon + Text + optional Badge + optional trailing node.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every item's selected colour and background come from tokens; no literal.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Sidebar, SidebarGroup and SidebarItem"
```

### Task 10: Toolbar and ToolbarGroup

Read first: §5.2, §7.4, §9.1 (regular shell row).

**Files:**
- Create: `packages/ui/src/components/Toolbar/Toolbar.tsx`, `ToolbarGroup.tsx`, `toolbar.css`, `Toolbar.gallery.tsx`; `packages/ui/src/tokens/components/toolbar.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Toolbar/Toolbar.test.tsx`

**Interfaces:**
- Consumes: `surfaceRoot`, `Row`.
- Produces `Toolbar({ children }: { children: ReactNode })`. Renders a `.a-surface.a-toolbar` with `data-material="clear"`, a capsule radius, a `Row controls gap="xs"` of its children.
- Produces `ToolbarGroup({ children }: { children: ReactNode })`. A group inside the toolbar that stays visually together, with its own rounded background (if more than one group, a separator between them per §5.5).
- Produces tokens: `--toolbar-radius: var(--radius-control)`, `--toolbar-padding-block: var(--ref-space-4)`, `--toolbar-padding-inline: var(--ref-space-6)`, `--toolbar-gap: var(--gap-xs)`, `--toolbar-group-separator: var(--separator)`, `--toolbar-min-block-size: var(--control-height-lg)`.

- [ ] **Step 1: Write the failing test**

- Shape: 32 px tall at 1280 (lg control height), capsule radius, clear material.
- A Toolbar with a `SearchField` (Task 11), a primary `New` button and a glass `More` icon-only button renders all three at 32 px tall with 8 px between them, and no overlap under touch (Task 5 rule).
- Two `ToolbarGroup`s show a `--separator` hairline between them, 10 px gap.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Toolbar`
Expected: FAIL.

- [ ] **Step 3: Implement Toolbar**

Simple composition — Row with glass surfacing and the control row rule for neighbours.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every size, gap and colour reads a token.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Toolbar and ToolbarGroup"
```

### Task 11: SearchField

Read first: §7.3 (`SearchField`); §9.1 (regular toolbar search capsule, compact search circle).

**Files:**
- Create: `packages/ui/src/components/SearchField/SearchField.tsx`, `search-field.css`, `SearchField.gallery.tsx`; `packages/ui/src/tokens/components/search-field.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`, `packages/ui/test/types.check.tsx`
- Test: `packages/ui/src/components/SearchField/SearchField.test.tsx`

**Interfaces:**
- Consumes: RAC `SearchField`, `Input`, `Icon`.
- Produces `searchFieldOptions = { variant: ['glass', 'inline'] } as const` and `type SearchFieldVariant`.
- Produces `SearchFieldProps = Omit<AriaSearchFieldProps, 'className' | 'style'> & { variant?: SearchFieldVariant; placeholder?: string }`. No `className` or `style` reach the field.
- Produces `SearchField(props)`: `glass` renders a 206 px wide (regular) or 44 px round (compact) search capsule with a search icon and the input; `inline` renders a bordered input with `--field-border`.
- Produces tokens: `--search-field-radius: var(--radius-control)`, `--search-field-min-block-size: var(--control-height-lg)`, `--search-field-glass-inline-size-regular: 206px`, `--search-field-glass-inline-size-compact: var(--control-height-lg)`, `--search-field-padding-inline: var(--ref-space-10)`, `--search-field-gap: var(--gap-xs)`, `--search-field-icon-size: var(--icon-sm)`, `--search-field-bg-glass: var(--material-clear)`, `--search-field-border-inline: var(--field-border)`, `--search-field-color: var(--text-primary)`, `--search-field-placeholder-color: var(--text-secondary)`.

- [ ] **Step 1: Write the failing test**

- At 1280: `glass` SearchField is 206 × 32 px, capsule, clear material.
- At 390: `glass` is a 44 × 44 circle with only the icon showing until focused; focusing it expands to fill the available inline-size and reveals the input — assert on `data-focus-visible`.
- `inline` reads `--field-border` on all sides, same block size.
- Typing 'needs' sets the controlled `value` and calls `onChange` with that string. `Escape` clears when focused.
- `aria-label="Search"` is on the root via RAC; icon has `aria-hidden`.
- Contrast: `--search-field-placeholder-color` at 4.5:1 on each glass base — asserted through the gate's hover test matrix.
- axe passes; `types.check.tsx` rejects a `className` prop.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/SearchField`
Expected: FAIL.

- [ ] **Step 3: Implement SearchField**

RAC `SearchField` with the glass variant branching the layout. The compact circle grows through a container query on the parent toolbar's size, or through `density` from `ShellContext`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** `--search-field-placeholder-color` lands in the contrast gate.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add SearchField"
```

### Task 12: TabBar and Tab

Read first: §5.2, §7.4, §9.1 (compact), §9.5 (live — the tab bar does not animate), Review Focus 2.

**Files:**
- Create: `packages/ui/src/components/TabBar/TabBar.tsx`, `Tab.tsx`, `tab-bar.css`, `TabBar.gallery.tsx`; `packages/ui/src/tokens/components/tab-bar.css`; `packages/ui/test/probe-visualviewport.ts`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/TabBar/TabBar.test.tsx`

**Interfaces:**
- Consumes: `surfaceRoot`, `Icon`, `Link`, `Badge`, `ShellContext`.
- Produces `TabBar({ items, currentItemId }: { items: ReactNode; currentItemId: string })`. A `.a-surface.a-tab-bar` with `data-material="clear"`, floating above the content with `env(safe-area-inset-bottom)` padding and `env(keyboard-inset-height, 0)` margin-bottom.
- Produces `Tab({ id, icon, label, badge, href }: { id: string; icon: IconName; label: string; badge?: ReactNode; href: string })`. Stacked icon-above-label; selected shows accent ink; a badge sits top-right of the icon.
- Produces tokens: `--tab-bar-radius: var(--radius-sheet)`, `--tab-bar-inset-block-end: env(safe-area-inset-bottom, 0)`, `--tab-bar-keyboard-inset: env(keyboard-inset-height, 0)`, `--tab-bar-padding-block: var(--ref-space-6)`, `--tab-bar-padding-inline: var(--ref-space-10)`, `--tab-bar-min-block-size: 56px`, `--tab-bar-gap: var(--gap-xs)`, `--tab-color: var(--text-secondary)`, `--tab-color-selected: var(--accent-ink)`, `--tab-icon-size: var(--icon-md)`, `--tab-label-font: var(--type-caption-2)`.
- Produces `probe-visualviewport.ts`: `stubVisualViewport(heightDelta: number): () => void`. Replaces `window.visualViewport` with a stub that fires a `resize` event; returns a `restore` function.

- [ ] **Step 1: Write the failing test**

- At 390 × 844: the TabBar is 56 px tall, pinned bottom with `env(safe-area-inset-bottom)` padding.
- Five tabs render (Overview, Inbox, Missions, Assistant, More) and inflate their hit areas to 44 × 44.
- Review Focus 2: `stubVisualViewport(300)` (keyboard open) adds 300 px to the bottom inset; the tab bar's bottom is now 300 px above the viewport bottom. After `restore()`, the position returns.
- Inbox has a Badge 3 top-right of the icon.
- `currentItemId` matching a Tab sets `aria-current="page"` and the accent-ink label.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/TabBar`
Expected: FAIL.

- [ ] **Step 3: Implement TabBar**

RAC `Link` per tab; TabBar reads `ShellContext` so it hides outside compact. The `visualViewport.resize` listener updates a CSS custom property `--_keyboard-inset`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the tab bar sits above the keyboard; selection colour passes contrast.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add TabBar and Tab"
```

### Task 13: ScrollEdge

Read first: §5.3 (scroll edge), §9.1 (per chrome piece), Review Focus 1.

**Files:**
- Create: `packages/ui/src/components/ScrollEdge/ScrollEdge.tsx`, `scroll-edge.css`, `ScrollEdge.gallery.tsx`; `packages/ui/src/tokens/components/scroll-edge.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/ScrollEdge/ScrollEdge.test.tsx`

**Interfaces:**
- Consumes: `ShellContext` to find the scroll root.
- Produces `scrollEdgeOptions = { position: ['top', 'bottom', 'inline-start', 'inline-end'] } as const`; `type ScrollEdgePosition`.
- Produces `ScrollEdge({ position = 'top', height, mask }: { position?: ScrollEdgePosition; height?: string; mask?: string })`. Reads the shell's scroll root; shows a `backdrop-filter: blur(10px)` strip with a gradient mask that fades in after the first pixel of scroll in the relevant direction. `height` and `mask` override the token defaults for compact-specific heights.
- Produces tokens: `--scroll-edge-blur: 10px`, `--scroll-edge-height-toolbar: 64px`, `--scroll-edge-height-tab-bar: 132px`, `--scroll-edge-height-status: 96px`, `--scroll-edge-mask: linear-gradient(to bottom, black 0%, black 50%, transparent 100%)`.

- [ ] **Step 1: Write the failing test**

- Review Focus 1: inside an AppShell at 1280 × 800 with 1200 px of content, a `ScrollEdge position="top"` under the toolbar has `opacity: 0` at scrollTop 0 and `opacity: 1` at scrollTop 1. After `scrollTo(0, 0)` the edge is gone again.
- `backdrop-filter: blur(10px)` is in the computed style.
- At 390 × 844, `height` defaults to `--scroll-edge-height-tab-bar` when positioned bottom.
- The mask is applied with `mask-image`.
- axe passes (decorative, `aria-hidden`).

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/ScrollEdge`
Expected: FAIL.

- [ ] **Step 3: Implement ScrollEdge**

Use a single scroll listener per shell (debounced through `requestAnimationFrame`); publish `scrollTop`, `scrollLeft`, `scrollWidth` and `scrollHeight` into CSS custom properties `--scroll-top`, `--scroll-left`, `--scroll-width`, `--scroll-height` on the shell root. `ScrollEdge` reads those from inherit. The gradient mask stays constant; opacity is driven by `clamp(0, var(--scroll-top), 1)`-style expressions (via `calc(var(--scroll-top) * 1px * 0)`-style tricks with `@container style(--scroll-top > 0)` — Chromium supports CSS style queries). If style queries fail in a test, fall back to a React effect that toggles `data-shown` on the edge based on `scrollTop > 0`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** `--scroll-edge-*` tokens read §5.3 heights.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add ScrollEdge"
```

### Task 14: PageHeader

Read first: §7.4 (`PageHeader`), §5.6 (large title), §9.2.

**Files:**
- Create: `packages/ui/src/components/PageHeader/PageHeader.tsx`, `page-header.css`, `PageHeader.gallery.tsx`; `packages/ui/src/tokens/components/page-header.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/PageHeader/PageHeader.test.tsx`

**Interfaces:**
- Consumes: `Text`, `Row`.
- Produces `PageHeader({ title, subtitle, actions }: { title: string; subtitle?: ReactNode; actions?: ReactNode })`. A `<header class="a-page-header">` with large-title text (30 px regular, 34 px compact), a subtitle in `--type-subheadline` and an inline-end actions slot.
- Produces tokens: `--page-header-gap: var(--gap-xs)`, `--page-header-padding-block: var(--ref-space-12)`, `--page-header-title-font: var(--type-large-title)`, `--page-header-title-tracking: var(--type-large-title-tracking)`, `--page-header-subtitle-color: var(--text-secondary)`, `--page-header-actions-min-inline-size: 0`.

- [ ] **Step 1: Write the failing test**

- Shape: `header.a-page-header`; title in `h1.a-page-header-title` at 30 px / 36 px (1280) and 34 px (390); subtitle secondary text.
- Round-1 content: `title="Good evening"`, `subtitle="Monday, 8 December"`, `actions={<Row controls><SearchField /> <Button icon="plus" label="New" /> <Button variant="glass" icon="ellipsis" label="More" /></Row>}`. Everything in the actions row aligns centre-end.
- Review Focus 3: a 120-character unbroken title keeps the page width (no horizontal scroll at 1280).
- `textSize: 'largest'`: title 37.5 px (1280) and 42.5 px (390); wraps rather than overflows.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/PageHeader`
Expected: FAIL.

- [ ] **Step 3: Implement PageHeader**

Flex row with the actions pinned inline-end; title wraps freely; subtitle below the title.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the large title inherits the §5.6 size and tracking.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add PageHeader"
```

### Task 15: Sheet

Read first: §7.8, §5.3 (scrim), §5.4 (sheet radius), §9.1, §9.5 (overlay focus trap); Review Focus 3.

**Files:**
- Create: `packages/ui/src/components/Sheet/Sheet.tsx`, `sheet.css`, `Sheet.gallery.tsx`; `packages/ui/src/tokens/components/sheet.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Sheet/Sheet.test.tsx`

**Interfaces:**
- Consumes: RAC `Modal`, `Dialog`, `DialogTrigger`, `ShellContext`.
- Produces `sheetOptions = { size: ['sm', 'md', 'lg'] } as const`; `type SheetSize`.
- Produces `SheetProps = { isOpen: boolean; onOpenChange(open: boolean): void; size?: SheetSize; title: string; children: ReactNode; footer?: ReactNode }`. The dialog's title is read from `title` and placed in an `h2.a-sheet-title`.
- Produces `Sheet(props)`: renders through RAC `Modal` into `ShellContext.overlayModal`. On regular, the sheet centres on the content, 520 × auto (size `md`). On compact, it rises from the bottom, pinned to the bottom with the sheet radius on top corners only.
- Produces tokens: `--sheet-radius: var(--radius-sheet)`, `--sheet-radius-compact-top: var(--radius-sheet)`, `--sheet-max-inline-size-regular-sm: 400px`, `-md: 520px`, `-lg: 720px`, `--sheet-padding-block: var(--ref-space-20)`, `--sheet-padding-inline: var(--ref-space-20)`, `--sheet-gap: var(--gap-md)`, `--sheet-scrim: var(--scrim)`, `--sheet-scrim-blur: var(--scrim-blur)`.

- [ ] **Step 1: Write the failing test**

- Open: `isOpen` true mounts the sheet in `[data-anaya-overlay="modal"]`; close empties it.
- Focus trap: opening moves focus to the dialog's first tabbable element; `Tab` cycles inside; closing returns focus to the opener (a `Button`). Review Focus 3.
- Escape closes via `onOpenChange(false)`.
- Backdrop click: on regular, clicks on the scrim call `onOpenChange(false)`. On compact (390), clicks on the scrim above the sheet dismiss; clicks on the sheet's drag handle do not.
- Sheet at 390: `inset-block-end: 0`, radius only on the top corners (by reading `border-radius` as `26px 26px 0 0`).
- Review Focus 1: a long sheet scrolls under a header inside the sheet (the plan sheet from round 1).
- axe passes with labels wired through `aria-labelledby`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Sheet`
Expected: FAIL.

- [ ] **Step 3: Implement Sheet**

RAC `Modal` with `isDismissable` driven by a `useShell().densityComputed === 'regular'` branch (the dismissable area differs). Portal destination from context. The compact variant uses a `::backdrop` scrim per `--sheet-scrim`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** sheet radii follow §5.4.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Sheet"
```

### Task 16: Menu and MenuTrigger

Read first: §7.2 (`Menu`), §5.2 (overlay), §10 (keyboard); Review Focus 4.

**Files:**
- Create: `packages/ui/src/components/Menu/Menu.tsx`, `MenuTrigger.tsx`, `menu.css`, `Menu.gallery.tsx`; `packages/ui/src/tokens/components/menu.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Menu/Menu.test.tsx`

**Interfaces:**
- Consumes: RAC `Menu`, `MenuTrigger`, `Popover`, `Dialog`, `ShellContext`.
- Produces `Menu({ children, labelledBy }: { children: ReactNode; labelledBy?: string })`. Portaled into `ShellContext.overlayPopover`; thick glass material; min inline size 220 px.
- Produces `MenuItem({ id, label, icon?, shortcut?, destructive?, onAction }: { id: string; label: string; icon?: IconName; shortcut?: string; destructive?: boolean; onAction(): void })`.
- Produces tokens: `--menu-radius: var(--radius-sheet)`, `--menu-padding-block: var(--ref-space-6)`, `--menu-min-inline-size: 220px`, `--menu-item-radius: var(--radius-row)`, `--menu-item-padding-inline: var(--ref-space-10)`, `--menu-item-padding-block: var(--ref-space-6)`, `--menu-item-gap: var(--gap-sm)`, `--menu-item-icon-size: var(--icon-sm)`, `--menu-item-color: var(--text-primary)`, `--menu-item-color-destructive: var(--tone-critical-ink)`, `--menu-item-bg-hover: var(--selection-fill)`.

- [ ] **Step 1: Write the failing test**

- Open on click: `MenuTrigger` wraps a `Button`; clicking it opens `Menu` inside `[data-anaya-overlay="popover"]`.
- Review Focus 4: `ArrowDown` walks items with wrap at the end; a typed `S` jumps to the next item whose label starts with `S` (case-insensitive); `Escape` closes and returns focus to the trigger.
- A destructive item reads `--tone-critical-ink` and, on first `Enter`, shows an inline confirm (a second `Enter` triggers; `Escape` cancels).
- Keyboard shortcuts (Kbd text): visible as the `--text-secondary` colour.
- axe passes; `aria-labelledby` wires the trigger's accessible name.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Menu`
Expected: FAIL.

- [ ] **Step 3: Implement Menu**

RAC `Menu` with a thick-material `Popover` as the wrapper; destructive items are a local `.a-menu-item[data-destructive]` with the confirm state kept in Menu context.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the destructive ink passes contrast against thick glass.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Menu and MenuTrigger"
```

---

## Phase 3: Overview content and the screen

Thirteen tasks: eleven foundations used by the Overview, the pattern layer and the screen itself. Every stylesheet joins `anaya-ui.css` under a Phase 3 comment. The patterns live in `packages/ui/gallery/patterns/` per Decision 1 and never import outside `@anaya/ui`.

### Task 17: Symbol

Read first: §5.4 (symbol radius), §5.10 (symbols), §7.1 (`Symbol`).

**Files:**
- Create: `packages/ui/src/components/Symbol/Symbol.tsx`, `symbol.css`, `Symbol.gallery.tsx`; `packages/ui/src/tokens/components/symbol.css`
- Modify: `packages/ui/src/tokens/system.css` (add `--radius-symbol: calc(var(--symbol-size) * 0.28)` — resolved per component by a `--symbol-size` slot), `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Symbol/Symbol.test.tsx`

**Interfaces:**
- Produces `symbolHues = [...hues, 'graphite'] as const`, `type SymbolHue`. `symbolShapes = ['squircle', 'circle'] as const`; `symbolSizes = ['sm', 'md', 'lg', 'xl'] as const`.
- Produces `Symbol({ icon, hue, size = 'md', shape = 'squircle', label }: { icon: IconName; hue: SymbolHue; size?: SymbolSize; shape?: SymbolShape; label?: string })`. Renders `<span class="a-symbol" data-hue data-size data-shape>` holding the glyph in white. With a `label`, `role="img"` and `aria-label`; without, `aria-hidden="true"`.
- Produces tokens: `--symbol-sm` through `-xl` (already shipped in system.css), plus component tokens `--symbol-radius`, `--symbol-bg` (hue gradient: `linear-gradient(140deg, var(--hue-<h>), var(--solid-<h>))`), `--symbol-glyph-color: var(--ref-white)`, `--symbol-glyph-stroke: 1.5`, `--symbol-shadow: inset 0 0.5px 0 rgb(255 255 255 / 0.3)`.

- [ ] **Step 1: Write the failing test**

- Shape: `data-shape="squircle"` gives radius 8 px at md (28 px), 10 px at lg (36 px). `data-shape="circle"` gives 50 % radius.
- Hue: `data-hue="orange"` paints the orange gradient; `data-hue="graphite"` paints a gray gradient from gray hue.
- Glyph: `<Icon name="missions" />` inside; computed stroke width 1.5; colour `--ref-white`.
- axe passes with and without `label`; a label-less Symbol has `aria-hidden="true"`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Symbol`
Expected: FAIL.

- [ ] **Step 3: Implement Symbol**

Each hue is a `[data-hue]` block writing `--_bg` to its gradient. Size switches `--symbol-size` and derives `--symbol-radius`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** `--radius-symbol` resolves per instance (Decision 7 of step 1 covered the computed pattern).

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Symbol"
```

### Task 18: Dot, Badge and Separator

Read first: §5.9 (live dot motion), §7.1 (`Dot`, `Badge`, `Separator`).

**Files:**
- Create: `packages/ui/src/components/Dot/Dot.tsx`, `dot.css`, `Dot.gallery.tsx`; `packages/ui/src/components/Badge/Badge.tsx`, `badge.css`, `Badge.gallery.tsx`; `packages/ui/src/components/Separator/Separator.tsx`, `separator.css`, `Separator.gallery.tsx`; `packages/ui/src/tokens/components/dot.css`, `badge.css`, `separator.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Dot/Dot.test.tsx`, `Badge/Badge.test.tsx`, `Separator/Separator.test.tsx`

**Interfaces:**
- `dotOptions = { tone: ['neutral', 'info', 'success', 'warning', 'critical'] } as const`, `hue: readonly (SymbolHue)[]`, `live: [true, false]`. `Dot` reads one of `tone` or `hue`; precedence tested. `live` adds a soft pulse using `@keyframes` from `--duration-live` and `--ease-live`. Reduce-motion mode flattens the keyframe.
- `badgeOptions = { tone: ['neutral', 'critical'] } as const`. `Badge` renders a small capsule with the count text in `--text-on-solid` on `--tone-<t>-solid`.
- `separatorOptions = { inset: ['none', 'inline'] } as const`. `Separator` is an `<hr>` with `--separator` colour, `inline-size: 100%` and optional `margin-inline` inset.

- [ ] **Step 1: Write the failing test** (one file per component)

- `Dot live` has `animation-duration` of 2.4 s; with `reduceMotion: true`, 150 ms (the fast duration).
- `Dot tone="critical"` is `--tone-critical-hue`; `Dot hue="purple"` is `--hue-purple`. Both set: `hue` wins and a `console.warn` fires in dev.
- `Badge tone="critical">5</Badge>` is a small capsule with `--tone-critical-solid` background and white text; min size 18 px.
- `Separator` with `inset="inline"` has `margin-inline: var(--gap-md)`; colour `--separator`.
- axe passes on each.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- src/components/Dot src/components/Badge src/components/Separator`
Expected: FAIL.

- [ ] **Step 3: Implement the three components**

Small primitives; each stylesheet is 20 to 30 lines.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the live dot is the only motion in the Overview (§9.5); every other component is still.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Dot, Badge and Separator"
```

### Task 19: Section

Read first: §7.5 (`Section`), §7.4 (`PageHeader`) for voice; round-1 content.

**Files:**
- Create: `packages/ui/src/components/Section/Section.tsx`, `section.css`, `Section.gallery.tsx`; `packages/ui/src/tokens/components/section.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Section/Section.test.tsx`

**Interfaces:**
- Consumes: `Text`, `Link`, `Row`.
- Produces `Section({ title, count, link, children }: { title: string; count?: number; link?: { href: string; label: string }; children: ReactNode })`. Renders `<section class="a-section">` with a header `<h2>` holding `title` and an optional `<Text variant="subheadline" color="secondary">{count}</Text>`, and, if `link`, a right-aligned `Link variant="standalone" href={link.href}>{link.label}</Link>` (with the chevron).
- Produces tokens: `--section-gap: var(--gap-sm)`, `--section-title-font: var(--type-title-2)`, `--section-title-color: var(--text-primary)`, `--section-count-color: var(--text-secondary)`.

- [ ] **Step 1: Write the failing test**

- `title="Needs you"`, `count={3}`, `link={{ href: '/inbox', label: 'Show all' }}` — the header reads "Needs you 3" (two text nodes), "Show all" sits inline-end with a chevron.
- Compact: title in `--type-title-1` compact size (28 px); count still subheadline.
- axe passes; the `<h2>` is reachable.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Section`
Expected: FAIL.

- [ ] **Step 3: Implement Section**

Simple flex header with a label-links row.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** section title reads §5.6 title-2.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Section"
```

### Task 20: List, ListRow and CheckCircle

Read first: §7.6 (`List`, `ListRow`), §7.2 (`CheckCircle`), round-1 content (Today list).

**Files:**
- Create: `packages/ui/src/components/List/List.tsx`, `ListRow.tsx`, `list.css`, `List.gallery.tsx`; `packages/ui/src/components/CheckCircle/CheckCircle.tsx`, `check-circle.css`, `CheckCircle.gallery.tsx`; `packages/ui/src/tokens/components/list.css`, `check-circle.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/List/List.test.tsx`, `CheckCircle/CheckCircle.test.tsx`

**Interfaces:**
- Produces `List({ dividers = 'hairline', children }: { dividers?: 'none' | 'hairline'; children: ReactNode })`. Renders an inset `<ul role="list" class="a-list" data-dividers>`.
- Produces `ListRow({ leading, title, subtitle, trailing, onPress }: { leading?: ReactNode; title: ReactNode; subtitle?: ReactNode; trailing?: ReactNode; onPress?(): void })`. If `onPress`, renders as a RAC `Button` with `data-interactive` for hover and pressed states. Otherwise, a `<li>`.
- Produces `CheckCircle({ checked, onChange, label }: { checked: boolean; onChange(next: boolean): void; label: string })`. Renders a RAC `ToggleButton` shaped as a 24 × 24 circle; checked paints `--accent-solid` with the `check` glyph.
- Produces tokens: `--list-radius: var(--radius-inset)` (computed on parent), `--list-row-min-block-size: 44px`, `--list-row-padding-inline: var(--ref-space-10)`, `--list-row-padding-block: var(--ref-space-8)`, `--list-row-gap: var(--gap-sm)`, `--list-row-divider: var(--separator)`, `--check-circle-size: var(--icon-md)`, `--check-circle-radius: 50%`, `--check-circle-bg-checked: var(--accent-solid)`, `--check-circle-color-checked: var(--accent-on)`.

- [ ] **Step 1: Write the failing test**

- A `List` with three `ListRow`s inside a `Card` (so the concentric radius resolves) shows two hairlines between them in `--separator`.
- A `ListRow` with `onPress` is a button; keyboard `Enter` triggers.
- A row's leading slot shows a Symbol; trailing shows a `chevron-right` Icon.
- `CheckCircle checked={false}` is unchecked (no fill); after `userEvent.click`, `onChange(true)` is called once; after a Space press, called again.
- axe passes on List with and without interactive rows.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- src/components/List src/components/CheckCircle`
Expected: FAIL.

- [ ] **Step 3: Implement List, ListRow and CheckCircle**

Keep each small; the heavy lifting is in the row.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every row is at least 44 × 44 on compact/touch.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add List, ListRow and CheckCircle"
```

### Task 21: Tile

Read first: §7.5 (`Tile`), round-1 Home tiles.

**Files:**
- Create: `packages/ui/src/components/Tile/Tile.tsx`, `tile.css`, `Tile.gallery.tsx`; `packages/ui/src/tokens/components/tile.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Tile/Tile.test.tsx`

**Interfaces:**
- Consumes: `surfaceRoot`, `Symbol`, `Text`.
- Produces `Tile({ symbol, label, value, detail, status }: { symbol: ReactNode; label: string; value: ReactNode; detail?: ReactNode; status?: ReactNode })`. Inset material; 2-row grid inside a card.
- Produces tokens: `--tile-padding-block: var(--ref-space-12)`, `--tile-padding-inline: var(--ref-space-12)`, `--tile-radius: var(--radius-inset)`, `--tile-gap: var(--gap-xs)`, `--tile-value-font: var(--type-title-3)`, `--tile-label-color: var(--text-secondary)`, `--tile-detail-color: var(--text-secondary)`.

- [ ] **Step 1: Write the failing test**

- A tile reads label `Power`, value `On grid`, detail `231 V. Backup battery ready.`; renders a `Symbol hue="green"` leading, and a status `Dot tone="success"` beside the value.
- Shape: inset material; radius computed by concentric rule inside a `Card`.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Tile`
Expected: FAIL.

- [ ] **Step 3: Implement Tile**

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every Home tile uses one token for its radius.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Tile"
```

### Task 22: Timeline

Read first: §7.6 (`Timeline`), round-1 Recent.

**Files:**
- Create: `packages/ui/src/components/Timeline/Timeline.tsx`, `timeline.css`, `Timeline.gallery.tsx`; `packages/ui/src/tokens/components/timeline.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Timeline/Timeline.test.tsx`

**Interfaces:**
- Produces `Timeline({ events }: { events: TimelineEvent[] })` where `TimelineEvent = { id: string; icon?: IconName; title: ReactNode; when: string; hue?: SymbolHue }`. Renders a vertical rail of events with a 2 px gutter, each event's row composed of a `Dot hue={e.hue ?? 'gray'}` on the rail and the title and `when`.
- Produces tokens: `--timeline-gap: var(--gap-sm)`, `--timeline-rail-color: var(--separator)`, `--timeline-rail-width: 2px`, `--timeline-dot-size: 10px`, `--timeline-when-color: var(--text-secondary)`.

- [ ] **Step 1: Write the failing test**

- Four events from the round-1 Recent brief render; the rail reaches from the first dot to the last.
- Each event's "when" ("18 min ago") is `--text-secondary`.
- axe passes; the list is a `<ol role="list">`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Timeline`
Expected: FAIL.

- [ ] **Step 3: Implement Timeline**

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** every colour reads a token.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Timeline"
```

### Task 23: Carousel

Read first: §7.5 (`Carousel`), §9.1 (compact), round-1 Needs you on phone.

**Files:**
- Create: `packages/ui/src/components/Carousel/Carousel.tsx`, `carousel.css`, `Carousel.gallery.tsx`; `packages/ui/src/tokens/components/carousel.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Carousel/Carousel.test.tsx`

**Interfaces:**
- Produces `Carousel({ children, ariaLabel }: { children: ReactNode; ariaLabel: string })`. A horizontal scroll container with CSS scroll-snap (`scroll-snap-type: inline mandatory`; each child `scroll-snap-align: start`), keyboard-navigable (arrow-left and arrow-right move snaps when focused), and a safe-area-aware inline padding on compact.
- Produces tokens: `--carousel-gap: var(--gap-md)`, `--carousel-item-min-inline-size: 288px`, `--carousel-padding-inline: var(--page-inset-inline)`, `--carousel-radius-mask: 10px` (fades items that reach the edges).

- [ ] **Step 1: Write the failing test**

- Three items inside a Carousel at 390 wide show one and a half (288 + gap); arrow-right on the carousel moves scroll-left by 288 + gap.
- `scroll-snap-type: inline mandatory` is set on the root; each item has `scroll-snap-align: start`.
- The axe tree marks the Carousel with `role="region"` and `aria-label` from the prop.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Carousel`
Expected: FAIL.

- [ ] **Step 3: Implement Carousel**

Use native scroll-snap. The keyboard move writes to `scrollLeft` with `behavior: smooth` when motion is allowed; `instant` when Reduce motion is on.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the Carousel does not animate on its own (§9.5).

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Carousel"
```

### Task 24: ProgressBar and Meter

Read first: §5.11 (tracks and bars), §7.7 (`ProgressBar`, `Meter`), round-1 missions progress and Money budget; Review Focus 5.

**Files:**
- Create: `packages/ui/src/components/ProgressBar/ProgressBar.tsx`, `progress-bar.css`, `ProgressBar.gallery.tsx`; `packages/ui/src/components/Meter/Meter.tsx`, `meter.css`, `Meter.gallery.tsx`; `packages/ui/src/tokens/components/progress-bar.css`, `meter.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/ProgressBar/ProgressBar.test.tsx`, `Meter/Meter.test.tsx`

**Interfaces:**
- Consumes: `ShellContext` (live region).
- Produces `ProgressBar({ value, max = 1, label, tone, hue, live }: { value: number; max?: number; label: string; tone?: Tone; hue?: SymbolHue; live?: { source: string } })`. Renders a RAC `ProgressBar` 6 px tall; `--radius-indicator`.
- Produces `Meter({ segments, label }: { segments: { label: string; value: number; tone?: Tone; hue?: SymbolHue }[]; label: string })`. 8 px tall; 2 px gap between segments.
- Produces tokens: `--progress-bar-block-size: 6px`, `--progress-bar-track: var(--fill-secondary)`, `--progress-bar-value: var(--accent-solid)`, `--progress-bar-radius: var(--radius-indicator)`, `--meter-block-size: 8px`, `--meter-gap: 2px`, `--meter-radius: var(--radius-indicator)`.

- [ ] **Step 1: Write the failing test**

- A ProgressBar with `value={0.6}` paints 60 % of the inline size in `--accent-solid`.
- Review Focus 5: a ProgressBar with `live={{ source: 'mission-139' }}` and `value` changing from 0.2 to 0.5 to 0.8 within 400 ms announces **once** through the shell live region (read `[aria-live="polite"]`'s textContent after each change; expect one announcement).
- `tone="critical"` paints `--tone-critical-solid`; `hue="teal"` paints `--hue-teal`.
- A Meter with four segments totaling 1.0 paints four strips with 2 px gaps.
- axe passes; both expose values through `role="progressbar"` and `role="meter"` with labels.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- src/components/ProgressBar src/components/Meter`
Expected: FAIL.

- [ ] **Step 3: Implement ProgressBar and Meter**

The live announcement rides on `useShell().live.announce(source, '…')` after a timer check in `useEffect`.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** the 6 and 8 px heights are tokenized.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add ProgressBar and Meter"
```

### Task 25: ProgressRing and StatusLabel

Read first: §5.11 (rings), §7.7 (`ProgressRing`, `StatusLabel`), round-1 Claude usage.

**Files:**
- Create: `packages/ui/src/components/ProgressRing/ProgressRing.tsx`, `progress-ring.css`, `ProgressRing.gallery.tsx`; `packages/ui/src/components/StatusLabel/StatusLabel.tsx`, `status-label.css`, `StatusLabel.gallery.tsx`; `packages/ui/src/tokens/components/progress-ring.css`, `status-label.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/ProgressRing/ProgressRing.test.tsx`, `StatusLabel/StatusLabel.test.tsx`

**Interfaces:**
- Produces `ProgressRing({ value, max = 1, label, caption, hue, tone }: { value: number; max?: number; label: string; caption?: string; hue?: SymbolHue; tone?: Tone })`. SVG ring, 64 × 64 regular, 72 × 72 compact, stroke 7, round caps. A caption sits in the centre (`--type-title-3`).
- Produces `StatusLabel({ label, tone, hue, live }: { label: string; tone?: Tone; hue?: SymbolHue; live?: boolean })`. Renders a `Dot` + `Text` row; `live` passes to the Dot.
- Produces tokens: `--progress-ring-size: 64px`, `--progress-ring-size-compact: 72px`, `--progress-ring-stroke: 7`, `--progress-ring-track: var(--fill-secondary)`, `--progress-ring-value: var(--accent-solid)`, `--progress-ring-caption-color: var(--text-primary)`, `--status-label-gap: var(--gap-xs)`.

- [ ] **Step 1: Write the failing test**

- A ProgressRing with `value={0.62}` and `caption="62%"` paints 62 % of the ring circumference; caption shows in the centre; role `meter`.
- At 390: the ring is 72 × 72.
- StatusLabel `label="Building"`, `hue="blue"`, `live` renders a blue live dot and the word Building.
- axe passes.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- src/components/ProgressRing src/components/StatusLabel`
Expected: FAIL.

- [ ] **Step 3: Implement ProgressRing and StatusLabel**

ProgressRing: SVG with `stroke-dasharray` computed from circumference × value.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** stroke width and the two sizes come from tokens.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add ProgressRing and StatusLabel"
```

### Task 26: Overview patterns

Read first: §6.5 (no CSS, className or style), §8.1 (patterns), round-1 `_shared/content.md`.

**Files:**
- Create: `packages/ui/gallery/patterns/NeedsYouCard.tsx`, `NeedsYouCard.test.tsx`; `MissionRow.tsx`, `MissionRow.test.tsx`; `UsageRings.tsx`, `UsageRings.test.tsx`; `HomeTiles.tsx`, `HomeTiles.test.tsx`; `BudgetSummary.tsx`, `BudgetSummary.test.tsx`; `TodayList.tsx`, `TodayList.test.tsx`; `ActivityList.tsx`, `ActivityList.test.tsx`; `PlanSheet.tsx`, `PlanSheet.test.tsx`
- Create: `packages/ui/gallery/content/overview.ts`, `packages/ui/gallery/content/modules.ts`

**Interfaces:**
- Content types in `content/overview.ts`:
  - `interface NeedsYouItem { id: string; title: string; detail: string; icon: IconName; hue: SymbolHue; actions: { primary: string; secondary?: string }; href: string }`
  - `interface Mission { id: string; title: string; repo: string; stage: 'Building' | 'Testing' | 'Waiting for you' | 'Delivered'; detail: string; elapsed: string; progress: number; hue: SymbolHue; live: boolean }`
  - `interface UsageSession { current: { value: number; resetsIn: string }; week: { value: number; resetsAt: string }; weekOpus: { value: number }; billing: string }`
  - `interface HomeTileRow { id: string; icon: IconName; hue: SymbolHue; label: string; value: string; detail: string }`
  - `interface BudgetMonth { spent: number; budget: number; currency: string; segments: { label: string; value: number; hue: SymbolHue }[]; reviewCount: number }`
  - `interface TodayItem { id: string; title: string; when: 'today' | 'tomorrow' | string; tone?: Tone }`
  - `interface ActivityItem { id: string; title: string; when: string; icon: IconName; hue: SymbolHue }`
  - `interface PlanTask { id: string; title: string; repo: string }`
  - Exported constants hold the round-1 data verbatim for Monday 8 Dec 2026 8:40 PM.
- Module registry in `content/modules.ts`: one array of `{ id: string; label: string; icon: IconName; hue: SymbolHue; group?: 'Engineering' | 'Life' | 'Home'; route: string; badge?: number }`.
- Each pattern takes a typed data object and returns a composed component tree. No CSS, no `className`, no `style`.

- [ ] **Step 1: Write the failing tests**

- `NeedsYouCard` renders the round-1 entry 1 (Approve the plan for "Add CSV export to invoices"): a `Card` with a `Symbol hue="purple"` leading, a title, detail copy, and a Row with `Button variant="tinted"` "Review plan" and `Button variant="plain"` "Later". axe passes.
- `MissionRow` renders mission 1 (Rate-limit the public API): a `ListRow` with the mission title and the stage `StatusLabel` building, live blue, and a `ProgressBar` 60 %.
- `UsageRings` renders three rings in a Grid for the Claude usage section.
- `HomeTiles` renders six tiles in a Grid for the Home section with the round-1 copy.
- `BudgetSummary` renders `Text` large-title ৳18,240 of a ৳30,000 budget; a Meter of four segments; a `List` with "2 expenses to review" as an interactive row.
- `TodayList` renders four CheckCircle rows; the overdue tomorrow row shows `tone="critical"` on its value.
- `ActivityList` renders a Timeline of four events.
- `PlanSheet` renders inside a `Sheet` with five tasks and the approve/change/cancel buttons; focus trap tested.
- Every pattern test asserts the pattern imports only from `@anaya/ui` or `@anaya/ui/gallery` (through a regex over its source text — the test reads the source via `?raw`).

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- gallery/patterns`
Expected: FAIL.

- [ ] **Step 3: Implement the patterns and the content files**

The patterns mirror the round-1 composition of §8.1 (`NeedsYouCard`: Card + Symbol + Text + Button; `MissionRow`: ListRow + Symbol + StatusLabel + ProgressBar + Text; `UsageRings`: ProgressRing × 3 + Text + ListRow; `HomeTiles`: Grid + Tile; `BudgetSummary`: Text + Meter + List; `TodayList`: List + CheckCircle + Text; `ActivityList`: Timeline).

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** patterns compose only `@anaya/ui` components; no CSS leaks in.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/gallery
git commit -m "feat(gallery): add the Overview patterns and the round-1 content"
```

### Task 27: Screen plumbing in the gallery

Read first: §6.7, §9.2 (document title), §14 (step 2 exit), the gallery kit from step 1 Task 1.

**Files:**
- Create: `packages/ui/gallery/ScreenPage.tsx`, `packages/ui/gallery/screens.ts`
- Modify: `packages/ui/src/gallery.ts` (export `defineScreen`, `ScreenEntry`), `packages/ui/gallery/entries.ts` (collect screens through `import.meta.glob('./screens/*.tsx', { eager: true, import: 'default' })`), `packages/ui/gallery/App.tsx` (second group in the component nav: "Screens"), `packages/ui/test/gallery.test.tsx` (coverage includes screens; axe matrix runs for them)

**Interfaces:**
- Produces, in `src/gallery.ts`:
  - `type ScreenViewport = 'regular' | 'compact'`
  - `interface ScreenEntry { kind: 'screen'; name: string; render(viewport: ScreenViewport): ReactNode }`
  - `defineScreen(entry: Omit<ScreenEntry, 'kind'>): ScreenEntry`
  - `type AnyGalleryEntry = GalleryEntry | ScreenEntry` and a kind guard.
- Produces, in `gallery/ScreenPage.tsx`: `ScreenPage({ entry })` that renders the regular view and a compact iframe (390 × 844) with `density="compact"` forced via a URL query, side by side on desktop, stacked on narrow.
- Produces, in `gallery.test.tsx`: `test.each` iterates both kinds; screens have no options grid, so coverage asserts the screen renders inside a `.a-app-shell`.

- [ ] **Step 1: Write the failing test**

- `defineScreen` produces an entry with `kind: 'screen'` and a render function.
- The App groups entries by kind in the nav: "Components" then "Screens".
- Rendering a screen entry at 1280 shows one `.a-app-shell`; a compact iframe; both regular and compact under axe.
- The document title updates to `<Screen> · Anaya` when a screen is active.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/gallery.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement defineScreen and ScreenPage**

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: PASS.

- [ ] **Design-system check:** screens inherit the same gallery infrastructure (settings, URL state, iframe).

- [ ] **Step 5: Commit**

```bash
git add packages/ui/src/gallery.ts packages/ui/gallery
git commit -m "feat(gallery): add defineScreen and the screen entry plumbing"
```

### Task 28: Overview screen

Read first: round-1 content brief; §9.1, §9.2; design doc §14 step 2 exit check.

**Files:**
- Create: `packages/ui/gallery/screens/overview.tsx`, `packages/ui/gallery/screens/overview.test.tsx`
- Modify: `packages/ui/gallery/content/overview.ts`, `packages/ui/gallery/content/modules.ts` (if the screen needs additions)

**Interfaces:**
- Consumes: every pattern in Task 26, every component in Phases 2 and 3.
- Produces `defineScreen({ name: 'Overview', render: (viewport) => <OverviewScreen viewport={viewport} /> })`, where `OverviewScreen` composes `AppShell`, `Sidebar`, `Toolbar`, `TabBar`, `PageHeader`, `Section`s and the Overview patterns.

- [ ] **Step 1: Write the failing test**

- Round-1 shape, regular: the sidebar's `aria-current="page"` is on "Overview"; the toolbar has a `SearchField`, a primary `New` button and a glass `More`; the `PageHeader` reads "Good evening" with the Monday-8-December subtitle.
- The content stacks: a Needs you Section with three `NeedsYouCard`s; a Missions Section with three `MissionRow`s; a Claude usage Section with `UsageRings`; a Home Section with the six Home tiles; a Today Section with four CheckCircle rows; a Money Section with `BudgetSummary`; a Security Section (two critical vulnerabilities and a note); a Recent Section with `ActivityList`.
- Compact: `TabBar` visible; `Sidebar` hidden; Needs you renders as a `Carousel`; the Home tiles are two columns; sheet behaviour is bottom-rising.
- Click: `Review plan` on the first Needs you entry opens the `PlanSheet`; focus moves into the sheet; Esc closes.
- axe passes.
- Blur budget: the rendered Overview has ≤16 blurred surfaces (Decision 5).
- Visual regression baselines exist for regular × (light, dark) × (blue, purple) × (reduce transparency off, on) × (increase contrast off, on) and compact × (light, dark) × (blue, purple) × off/on × off/on. On first run the baselines write; subsequent runs compare.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- gallery/screens`
Expected: FAIL (patterns compose, baselines do not exist).

- [ ] **Step 3: Implement OverviewScreen and record baselines**

- Build `OverviewScreen` by composing patterns. No CSS.
- Run `UPDATE_SCREENSHOTS=1 npm test -w @anaya/ui -- gallery/screens` to write the baselines. Check the files into git.
- Verify every baseline looks like round 1 side by side (by eye). If not, iterate the patterns, not the components.

- [ ] **Step 4: Run tests and gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint && npm run build -w @anaya/ui`
Expected: PASS.

- [ ] **Design-system check:** the full screen uses only components and patterns; no literal reaches the DOM.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/gallery/screens packages/ui/test/__screenshots__
git commit -m "feat(gallery): rebuild the Overview as a gallery screen"
```

---

## Phase 4: Performance gates and owner sign-off

Four tasks that make §11's performance row run end to end and hand the Overview to the owner for sign-off, before step 3's round-2 screens arrive.

### Task 29: Visual regression gate

Read first: §11 (visual regression row), Decision 3 of this plan, step 1 Decision 11.

**Files:**
- Create: `packages/ui/test/screenshot.ts`, `packages/ui/.vitest/screenshots.config.json`
- Modify: `packages/ui/vitest.config.ts` (enable `test.screenshotFailures: true` and register `toMatchScreenshot`), `.github/workflows/ci.yml` (upload mismatched screenshots as an artifact on failure)
- Test: `packages/ui/gallery/screens/overview.test.tsx` and every component gallery test grow a baseline assertion

**Interfaces:**
- Produces `snapshot(view: RenderResult, name: string): Promise<void>`: wraps `page.screenshot` with the project's threshold (0.1 %) and anti-alias allowance (1 px), writing to `test/__screenshots__/<name>.png`. Component tests use this once per entry at default settings (light, blue); screen tests iterate the full axes.

- [ ] **Step 1: Write the failing tests**

- `Button.test.tsx` adds `await snapshot(view, 'Button-default')` on the default combo.
- `Card.test.tsx`, `Surface.test.tsx` and every Phase 2 and Phase 3 component test do the same — one baseline each, at the default setting.
- `overview.test.tsx` runs the full matrix.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `npm test -w @anaya/ui`
Expected: FAIL: no baselines.

- [ ] **Step 3: Implement snapshot and record baselines**

- Write `screenshot.ts`.
- Run with `UPDATE_SCREENSHOTS=1` to write baselines.
- Commit the PNGs.

- [ ] **Step 4: Run the suite**

Run: `npm test -w @anaya/ui`
Expected: PASS.

- [ ] **Design-system check:** baselines exist for every component and screen; CI fails on drift.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/test/__screenshots__ packages/ui/test/screenshot.ts packages/ui/vitest.config.ts packages/ui/.vitest .github/workflows/ci.yml
git commit -m "test(ui): add visual regression baselines for components and the Overview"
```

### Task 30: Blur budget gate

Read first: §5.3 (performance budget, line 165), §11 (performance row), Decision 5 of this plan.

**Files:**
- Create: `packages/ui/test/blur-budget.ts`
- Modify: `packages/ui/gallery/screens/overview.test.tsx` (uses `countBlurredSurfaces`)
- Test: `packages/ui/test/blur-budget.test.ts`

**Interfaces:**
- Produces, in `test/blur-budget.ts`: `countBlurredSurfaces(root: Element): number` — walks `root.querySelectorAll('*')`, reads `getComputedStyle(el).backdropFilter`, matches `/blur\(\s*(\d+(?:\.\d+)?)px\s*\)/` and counts those where the matched px is > 0. Also exports `expectBlurWithinBudget(root: Element, budget = 16)` that throws with the actual count and the selectors contributing.

- [ ] **Step 1: Write the failing test**

- `blur-budget.test.ts`: a crafted DOM with 17 blurred surfaces fails; 16 passes.
- `overview.test.tsx`: `expectBlurWithinBudget(view.container)` at regular and compact.

- [ ] **Step 2: Run them and watch them fail**

Run: `npm test -w @anaya/ui`
Expected: FAIL if Overview exceeds the budget; otherwise PASS (and the crafted fixture test still RED until Step 3 lands). Address the first case by replacing extra blurred surfaces in the Overview with fills (§5.3 line 164).

- [ ] **Step 3: Implement the helper and resolve any Overview excess**

- [ ] **Step 4: Run the suite**

Run: `npm test -w @anaya/ui`
Expected: PASS.

- [ ] **Design-system check:** the Overview holds ≤16 blurred surfaces at both viewports.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/test
git commit -m "test(ui): count blurred surfaces against the \u00a75.3 budget"
```

### Task 31: CSS bundle budget

Read first: §11 (performance row), Decision 4 of this plan, step 1 Decision 11.

**Files:**
- Create: `packages/ui/test/bundle-size.test.ts`
- Modify: `packages/ui/package.json` (`"size:check"` script that depends on `build`), `.github/workflows/ci.yml` (run `npm run size:check` after `build`)

**Interfaces:**
- Produces `bundle-size.test.ts`: a `node --test`-style suite that reads `packages/ui/dist/gallery/assets/index-*.css`, asserts `stat.size <= 60 * 1024` and `gzipSize <= 12 * 1024`.

- [ ] **Step 1: Write the failing test**

Run: `npm run build -w @anaya/ui && node --test packages/ui/test/bundle-size.test.ts`
Expected: FAIL if the test file does not exist.

- [ ] **Step 2: Implement the test**

Use `node:fs` for size and `node:zlib`'s `gzipSync` for gzipped size.

- [ ] **Step 3: Run the build and the gate**

Run: `npm run build -w @anaya/ui && npm run size:check`
Expected: PASS (step 1 is 36 kB raw, 7.64 kB gzipped; step 2 is budgeted 60 kB / 12 kB).

- [ ] **Design-system check:** CI fails when the CSS bundle grows beyond the budget.

- [ ] **Step 4: Commit**

```bash
git add packages/ui/test/bundle-size.test.ts packages/ui/package.json .github/workflows/ci.yml
git commit -m "test(ui): fail the build when the CSS bundle grows past the step 2 budget"
```

### Task 32: Owner sign-off checkpoint and docs

Read first: §14 step 2 exit check; `CLAUDE.md`; `README.md`.

**Files:**
- Modify: `CLAUDE.md` (project state becomes "step 2 built"), `README.md` (tick the shell and Overview items, add a note that the gallery now hosts a round-1 Overview screen), `docs/design/design-system.md` (§14 step 2 marked done with a short summary and a link to the gallery screen, plus the M-8 built stylesheet note already landed in Task 4), `.superpowers/sdd/2026-12-22-shell-and-overview/progress.md` (new SDD ledger)
- Run: the full gates one last time; capture two screenshots (desktop and phone) of the Overview and share with the owner outside the repository

- [ ] **Step 1: Run the full suite and the build**

Run: `npm ci && npx playwright install chromium && npm run icons:check && npm run lint && npm run typecheck && npm test && npm run css:drift && npm run build -w @anaya/ui && npm run size:check`
Expected: every command exits 0.

- [ ] **Step 2: Update the docs**

- `CLAUDE.md`: change the project-state paragraph to name step 2 as built, with shell + Overview; keep the §14 pointer.
- `README.md`: tick "Shell and Overview", list the new gallery screen, add `npm test` and `npm run size:check` if missing.
- `docs/design/design-system.md`: mark step 2 as done in §14 (one sentence), point at the Overview gallery screen name.
- Start the SDD ledger at `.superpowers/sdd/2026-12-22-shell-and-overview/progress.md` with the plan reference, the branch, and the 32 task-review rows (to be filled in during execution).

- [ ] **Step 3: Capture Overview screenshots for the owner**

Run: `npm run gallery &`, then `npx playwright screenshot --full-page --viewport-size="1280,900" --wait-for-selector="h1" "<URL>?component=Overview" /tmp/overview-desktop.png` and `npx playwright screenshot --viewport-size="390,844" --wait-for-selector="h1" "<URL>?component=Overview&frame=compact&embed=1" /tmp/overview-phone.png`. Attach the two files outside the repository and share with the owner for the §14 step 2 sign-off.

- [ ] **Step 4: Commit the docs**

```bash
git add CLAUDE.md README.md docs/design/design-system.md
git commit -m "docs: record step 2 as built and name the Overview gallery screen"
```

- [ ] **Step 5: Hand-off**

- Write a short summary message to the owner: the branch name, the Overview gallery link, the gates run, the two screenshots.
- Wait for sign-off before merging to main. The owner's sign-off is the step-2 exit gate per §14.

---

## Self-review

- **Spec coverage.** Every row in §7.4 (navigation and chrome) and §7.5 (containers) has at least one task. §7.6 (lists and data) ships `List`, `ListRow`, `Timeline` (Tile and Carousel are in §7.5); `GridList`, `Table`, `KeyValue`, `StepTrack`, `CodeBlock`, `DiffView` and `Markdown` are not in step 2 and arrive with the round-2 screens in step 3 (§14). §7.7 (feedback) ships `ProgressBar`, `ProgressRing`, `Meter`, `StatusLabel`; `Spinner`, `Skeleton`, `Banner`, `Toast` and `EmptyState` move to step 3, when the Mission, Inbox and Money pages need them. §7.8 (overlays) ships `Sheet` and `Menu`; `Alert`, `Popover` and `Tooltip` move to step 3. §7.9 (conversation) is step 3 with the Assistant page. §9.5 (live region) and §9.1 (phone keyboard) each have a dedicated Review Focus entry. The backlog table in the final review report is enumerated across Tasks 1–5 (M-1 through M-8 and each ledger row flagged "Step 2").
- **Step scan.** Every step decides exactly one thing: a test with named assertions, an implementation with the signatures and tokens it reads, a verification command, or a commit. No step says "handle edge cases" or holds a complete function body.
- **Type consistency.** Names match across tasks: `ShellContext` in Task 8 is the one referenced in 9, 12, 13, 15 and 16; `SymbolHue` is used in Patterns and in the content types; `AppShellDensity`, `ScrollEdgePosition`, `SheetSize` and `TabBar`'s props line up.
- **Review Focus.** Every item is pinned: RF1 → Task 8 and Task 13, RF2 → Task 12 (with `probe-visualviewport.ts`), RF3 → Task 15, RF4 → Task 16, RF5 → Task 24.
- **Proportion.** The plan is under three times the length of the spec sections it quotes (§5.2–§5.11, §6, §7, §8, §9, §10 together ≈ 450 lines of design doc) and the file is 1,500–2,400 lines of plan, matching step 1's ratio.

Report:

- Line count: approximately 1,950 lines (final count checked at save).
- Tasks per phase: Phase 1 = 6, Phase 2 = 10, Phase 3 = 12, Phase 4 = 4; total 32.
- Gaps and open questions: (a) the Overview content file bakes a Monday-8-December moment, which the owner can refresh for a 2026-12-22 moment if they prefer — no plan change, one file edit; (b) container-query support for the `ScrollEdge` style-query trick in Task 13 may vary per Chromium build; the fallback is an effect-driven `data-shown`, mentioned in the task.
- Any Review-Focus item not pinned: none.
