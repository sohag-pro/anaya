# Anaya design system: Liquid Glass

| | |
|---|---|
| Status | Approved by the owner, 2026-12-08 |
| Applies to | Every screen, component, mockup and theme in the Anaya rebuild |
| Visual reference | Round 1, Option B: `docs/design/mockups/round-1/option-b-glass.html` |
| Related | Audit of the PHP app: `docs/audit/2026-12-08-anaya-php-audit.md` (kept local, not in the repository). Agent skill: `.claude/skills/anaya-design/SKILL.md`. Logo: `docs/design/logo/README.md` |

Decisions the project owner made are marked **(owner)**. Decisions I made while writing this are marked **(my call)** and listed together in §15 for review.

## Contents

1. Summary
2. Goals, non-goals, anti-goals
3. Constraints
4. Approaches considered
5. Design language
6. Architecture: one place for every value
7. Component catalog
8. Patterns and domain maps
9. App shell and responsive behavior
10. Accessibility
11. Quality gates
12. Governance
13. Browser features
14. Build order
15. Decisions
16. Left to the builder
17. Later

---

## 1. Summary

Anaya looks and behaves the way Apple might build it in 2026: the Liquid Glass language of macOS 26 and iOS 26. Navigation floats on clear glass over one ambient backdrop, content sits on glass cards, controls are capsules, and nothing moves unless something is happening. **(owner: Option B locked on 2026-12-08)**

The system is modular by construction **(owner)**:

- Every visual value (color, radius, size, spacing, blur, shadow, timing) is a CSS custom property defined in exactly one place.
- Every piece of UI is a shared component. Pages compose components; they never style them.
- The app, the component gallery and every future mockup load the same CSS, so one token change shows up everywhere at once.

The owner's example: the corner radius of primary buttons is `--button-primary-radius` in `packages/ui/src/tokens/components/button.css`. Change that line and every primary button in the app, the gallery and the mockups changes with it. §6.2 shows the whole chain.

## 2. Goals, non-goals, anti-goals

### Goals

1. **One home for every value.** A visual property is changed by editing one token, at the tier that matches the intent (one variant, one component, or the whole system).
2. **Reuse, not copies.** Pages and mockups are built from shared components. No component markup or CSS is duplicated.
3. **Apple-grade look and feel** on desktop, tablet and phone, following the Liquid Glass conventions.
4. **Accessible**: WCAG 2.2 AA, full keyboard use, screen readers, reduced motion, reduced transparency, increased contrast.
5. **Themeable by anyone who forks it** (Anaya is going open source **(owner)**): accent, appearance and text size at runtime; custom themes as one CSS file.
6. **Hard to break by accident.** Lint rules, a gallery, visual and contrast tests, and an agent skill keep contributors and coding agents inside the system.

### Non-goals

- Copying Apple pixel for pixel, or using Apple's assets. No SF Symbols, no San Francisco font files, no Apple logos, wallpapers or product names.
- Native apps. This is a responsive web app.
- A UI library for other products. `@anaya/ui` is built for Anaya; it can be extracted later.
- Design-tool sync (Figma). The gallery is the visual reference.
- Real refraction (SVG displacement lensing). Version 1 approximates Liquid Glass with blur, tint, rim light and motion.

### Anti-goals

The system exists to prevent these:

- Component CSS or markup copied into pages or mockups.
- Literal values (hex colors, pixel radii, shadows, font sizes, durations) outside the token files.
- Pages that style things, and utility-class soup.
- Motion as decoration.
- Code names in the UI (CONVOY, DOCKET and so on; see §5.12).

## 3. Constraints

- **Stack.** Laravel Rust + Inertia v3 + React + TypeScript + Vite, from the Laravel Rust React starter. The Inertia React adapter is alpha, so `@anaya/ui` does not import Inertia. It is plain React and runs on its own in the gallery.
- **Browsers.** The current and previous major versions of Safari (macOS and iOS), Chrome, Edge and Firefox. Core features must be Baseline; anything newer is progressive enhancement with a working fallback (§13).
- **Licenses.** Every dependency must allow an open-source release. React Aria Components (Apache-2.0), Inter (OFL-1.1) and Lucide (ISC) qualify.
- **Data.** Mockups, the gallery and docs use fictional data only.
- **Performance.** Backdrop blur is expensive; §5.3 sets a budget.
- **Text size.** Desktop body text is 13 px, the macOS size approved in round 1. Users can raise it (§6.8), and browser zoom works because sizes are in rem.

## 4. Approaches considered

### 4.1 Visual direction (owner, 2026-12-08)

| Option | Character | Outcome |
|---|---|---|
| A. Classic | macOS System Settings and Mail: opaque sidebar, grouped lists | Not picked |
| B. Liquid Glass | macOS Tahoe and iOS 26: floating glass sidebar, capsule toolbar, glass cards, one ambient backdrop, floating tab bar on phone | **Picked and locked** |
| C. Widgets | Home and Health style widget board, top tab bar | Not picked |

### 4.2 Styling architecture (my call)

| Approach | How it works | For | Against |
|---|---|---|---|
| **A. CSS-first design system (picked)** | Tokens are CSS custom properties in tiers. One stylesheet per component. React components emit a class and data attributes. Behavior comes from React Aria Components. | One source for the app, the gallery and static mockups. Runtime theming without a rebuild (accent, appearance, text size, reduce transparency). Pages can't style. Token names double as the public theming API for forks. | Contributors learn our components instead of utility classes. |
| B. Tailwind with cva (shadcn style) | Styles live in class strings inside components; tokens via the Tailwind theme. | Fast start, familiar to agents. | Values live in class strings, not tokens. Static mockups can't share it. Pages can still write any utility. Runtime theming is weaker. |
| C. CSS-in-JS (vanilla-extract, Panda) | Typed tokens and styles in TypeScript. | Type safety. | Tied to the build, so static mockups need a build too. Heavier for contributors. |

A wins because the requirement is "change it once, see it everywhere", mockups included. Only A gives one source to all three consumers plus runtime theming.

Consequence **(my call)**: Tailwind is removed from the starter. Layout comes from layout components (§7.10). One styling system, and no silent failures from utility classes that don't exist.

### 4.3 Behavior layer (my call)

React Aria Components (RAC) sit under every interactive component. RAC is unstyled; it handles keyboard, focus, screen readers, touch, and internationalization, and it exposes state as data attributes (`[data-pressed]`, `[data-focus-visible]`, `[data-selected]`) that our CSS reads directly. Radix and Base UI were the alternatives. RAC has the widest coverage (date pickers, tables, grid lists, toasts), and its state attributes fit the CSS-first model. Only `@anaya/ui` imports RAC.

## 5. Design language

### 5.1 Principles

1. **Content first.** Chrome floats and recedes; content carries the color.
2. **Depth means something.** Glass marks what floats: navigation, controls, sheets, and the cards that sit on the backdrop. Glass never sits on glass.
3. **One accent.** The accent color means "you can act here" or "this is selected". Status never uses it.
4. **Plain words.** Sentence case, no code names, verbs on buttons.
5. **Calm.** Nothing moves unless something is happening. Only live indicators pulse.
6. **Concentric shapes.** Nested corners share a center. Controls are capsules.
7. **Same thing, same look.** Every visual comes from a token and a component.

### 5.2 Layers

From back to front:

| Layer | What lives there | Material | z-index token |
|---|---|---|---|
| Backdrop | The ambient wallpaper | `--backdrop` | none |
| Content | Pages: cards, tiles, lists, charts | Regular glass for cards that sit on the backdrop; fills and inset surfaces inside them | `--z-content` (0) |
| Chrome | Sidebar, toolbar capsules, tab bar, search circle, scroll edge | Clear glass with float shadow | `--z-chrome` (100) |
| Overlay | Menus, popovers, tooltips, command palette | Thick glass | `--z-overlay` (200) |
| Modal | Sheets and alerts, over a scrim | Thick glass | `--z-modal` (300) |
| Notice | Toasts | Thick glass | `--z-notice` (400) |

Rules:

- Glass never sits on glass. Inside a glass surface, use fills (`--fill-*`) or the inset material.
- One backdrop per screen. Color in the content comes from content (symbols, rings, charts), never from tinted cards.

### 5.3 Materials

Values come from round-1 Option B.

| Material | Token | Light | Dark | Blur | Used for |
|---|---|---|---|---|---|
| Clear glass | `--material-clear` | white at 40% | rgb(38 42 74) at 36% | `--material-blur` 24px, `--material-saturate` 175% | Chrome |
| Regular glass | `--material-regular` | white at 62% | rgb(27 30 54) at 58% | 24px, saturate 175% | Content cards |
| Thick glass | `--material-thick` | rgb(250 251 255) at 86% | rgb(30 33 58) at 86% | `--material-blur-thick` 40px, saturate 175% | Sheets, menus, popovers, toasts |
| Inset | `--material-inset` | white at 52% | white at 6% | none | Tiles and lists inside a card or sheet; secondary buttons |
| Solid | `--material-*-solid` | 97% to 100% opaque version of each glass | same | none | Reduce transparency, increased contrast, no `backdrop-filter` support |

Every glass surface also gets:

- **Rim light**: a 1px gradient border drawn with a mask, bright at the top left and fading around the edge. `--rim-hi` white at 95% (dark: 34%), `--rim-mid` 60% (12%), `--rim-lo` 22% (4%).
- **Hairline**: `0 0 0 .5px var(--hairline)`, black at 7% (dark: black at 40%).
- **Shadow**: `--shadow-glass` for content, `--shadow-float` for chrome (§5.8).

**Scroll edge effect.** Where content scrolls under floating chrome, a strip fades it out with a 10px blur and a gradient mask: 64px under the desktop toolbar, 96px under the phone status area, 132px behind the phone tab bar. It appears only once the content has scrolled.

**Scrim** behind sheets: rgb(205 214 238) at 30% in light, black at 40% in dark, with an 8px blur.

**Performance budget (my call):**

- Blur only surfaces that sit directly on the backdrop or float above content. Never blur items inside a list, card or sheet.
- At most 16 blurred surfaces in view at once. Long collections go in one glass card with rows inside.
- Animate glass surfaces with `transform` and `opacity` only.

**Fallback.** When `backdrop-filter` is unsupported, or Reduce transparency or Increase contrast is on, every glass material switches to its solid version. That switch is one block in `tokens/themes/transparency.css`.

### 5.4 Shape

**Concentric rule:** an inner corner radius equals the outer radius minus the gap between the two edges, never below 4px. Components compute it rather than pick it: a container sets the context variables `--nest-radius` and `--nest-inset` (system tier), and children use `border-radius: max(var(--radius-min), calc(var(--nest-radius) - var(--nest-inset)))`.

**Controls are capsules**: radius equals half the height.

**Radius scale** (ref tokens, px): 3, 4, 6, 8, 10, 12, 14, 18, 22, 26, and capsule (9999). Names: `--ref-radius-3` through `--ref-radius-26`, `--ref-radius-capsule`.

| System token | Value (px) | Used for |
|---|---|---|
| `--radius-sheet` | 26 | Sheets; cards on phone |
| `--radius-card` | 22 regular, 26 compact | Content cards |
| `--radius-panel` | 18 | Floating sidebar (26 minus its 8px inset) |
| `--radius-row` | 10 | Sidebar items (18 minus 8), selectable rows |
| `--radius-inset` | computed by the concentric rule | Tiles and lists inside cards and sheets |
| `--radius-symbol` | 0.28 × symbol size (8 at 28px, 10 at 36px) | Tinted icon squircles |
| `--radius-control` | 9999 | Buttons, fields, search, segmented controls, tab bar |
| `--radius-indicator` | 3 | Progress tracks (6px tall) |
| `--radius-min` | 4 | Floor for computed radii |

### 5.5 Color

Colors are organized by role. Each hue has four forms:

- **Hue** (`--hue-<name>`): the vivid color, for icons, symbols, dots, rings, bars and chart series. Never for text.
- **Ink** (`--ink-<name>`): a text-safe version, at least 4.5:1 on every glass material and on its own tint.
- **Solid** (`--solid-<name>`): a fill that carries a white label at at least 4.5:1. Yellow carries a black label instead.
- **Tint** (`--tint-<name>`): the hue at 10% (light) or 20% (dark), for tinted backgrounds such as tinted buttons and selected rows.

Starting values. Hues are the Apple system colors used in round 1. Inks and solids were computed by moving OKLCH lightness until the contrast targets pass against the round-1 backdrop and all three glass materials; the seed script lives in the contrast test (§11).

| Hue | Hue light | Hue dark | Ink light | Ink dark | Solid |
|---|---|---|---|---|---|
| blue | #007AFF | #0A84FF | #0056BA | #A4CCFF | #006FF3 |
| green | #34C759 | #30D158 | #006925 | #59F176 | #018917 |
| orange | #FF9500 | #FF9F0A | #874C00 | #FFC587 | #BE5900 |
| red | #FF3B30 | #FF453A | #B90005 | #FFAB9E | #E71916 |
| purple | #AF52DE | #BF5AF2 | #8A28B6 | #E3B4FF | #A749D5 |
| teal | #30B0C7 | #40C8E0 | #026879 | #5DE0F8 | #008298 |
| indigo | #5856D6 | #5E5CE6 | #504CCC | #A9B2FF | #5856D6 |
| yellow | #FFCC00 | #FFD60A | #6F5700 | #FFD82C | hue, black label |
| pink | #FF2D55 | #FF375F | #B60033 | #FFA8AD | #E90044 |
| mint | #00C7BE | #63E6E2 | #016A65 | #68EBE7 | #03847D |
| brown | #A2845E | #AC8E68 | #765934 | #DBBC93 | #8D704A |
| gray | #8E8E93 | #8E8E93 | #5A5A5F | #CBCBD0 | #757579 |

The contrast test checks every material, the inset material, the selected row and the bare backdrop, and each button label under the hover wash. It also models the glass's backdrop saturation, applying `saturate(175%)` to each backdrop color in gamma sRGB and in linear light before compositing; the values above pass it.

**Accent.** One set of five tokens: `--accent` (hue), `--accent-ink`, `--accent-solid`, `--accent-on` (label color on the solid: `--ref-white`, or `--ref-black` for Yellow), `--accent-tint`. The default accent, blue, is defined in `tokens/system.css`; the other choices are `data-accent` blocks in `tokens/themes/accent.css`. Settings offers Blue, Purple, Pink, Red, Orange, Yellow, Green and Graphite (gray), each of which points the five tokens at that hue's forms.

**Tones** carry meaning: `neutral` (gray), `info` (blue), `success` (green), `warning` (orange), `critical` (red). Each tone has the same four forms: `--tone-critical-hue`, `-ink`, `-solid`, `-tint`. Success, warning and critical add a fifth, `-mark`, for bars and other graphics that carry state: the solid in light and the brighter hue in dark, so each one reaches 3:1 on glass in both appearances.

**Text:**

| Token | Light | Dark | Use |
|---|---|---|---|
| `--text-primary` | #000 | #FFF | Default text |
| `--text-secondary` | rgb(60 60 67 / .80) | rgb(235 235 245 / .72) | Secondary lines, placeholders |
| `--text-tertiary` | rgb(60 60 67 / .46) | rgb(235 235 245 / .42) | Disabled text and decorative glyphs only |
| `--text-on-solid` | #FFF | #FFF | Labels on solids |
| `--text-link` | `--accent-ink` | `--accent-ink` | Links |

**Fills** (backgrounds for controls, tracks and badges, after Apple's fill family): `--fill-primary` rgb(120 120 128) at 20% (dark 36%), `--fill-secondary` 16% (32%), `--fill-tertiary` 12% (24%), `--fill-quaternary` 8% (18%).

**Lines:** `--separator` rgb(60 60 67 / .14) (dark: white at 9%); `--hairline` black at 7% (dark: black at 40%); `--field-border` #848488 (dark: #9A9A9E), at least 3:1 on every material.

**Selection and hover in chrome:** `--selection-fill` white at 82% (dark: white at 7%) with accent-ink label and icon; `--hover-fill` white at 40% (dark: white at 7%).

**Backdrop:** `--backdrop` is the round-1 ambient gradient: four soft radial blobs (light: #C7DAFF, #E7D7FF, #C2EEE9, #D2E2FF on #EEF1F9; dark: #2A2E84, #42206F, #0A4C58, #13296B on #0A0D24).

**Brand:** `--brand-gradient`, 140deg from #5E5CE6 through #0A84FF (55%) to #40C8E0. Used for the logo and nothing else: the app icon background and the color mark (§5.13).

**Where we differ from Apple, and why** (all for WCAG 2.2 AA; each is one token to revert):

| Apple | Anaya | Reason |
|---|---|---|
| Secondary label at 60% | 80% light, 72% dark | 60% measures about 3.0:1 on the round-1 backdrop; 4.5:1 is required |
| Accent fill #007AFF with a white label | `--accent-solid` #006FF3 | #007AFF with white is 4.0:1 |
| Badges in #FF3B30 | `--solid-red` #E71916 | #FF3B30 with white is 3.6:1 |
| Tinted text in the vivid hue | Ink versions | Vivid hues measure 2.2 to 4.0:1 as text |
| Borderless text fields | 1px `--field-border` on form fields | Non-text contrast 3:1 (1.4.11) |
| Selected row shown by fill alone | Fill plus accent-ink label and icon | A state change must not rely on a 1.2:1 fill |
| Translucent focus ring | Solid ring in `--accent-ink` | Focus indicators need 3:1 |

**Color rules:**

- Accent is for primary actions, links, selection, focus and sidebar icons. Nothing else.
- Status uses tones, never the accent.
- Module identity colors come from the module registry (§8.2) and appear only in symbols and charts.
- Color is never the only signal. Pair it with text or an icon.

### 5.6 Typography

**Fonts:**

- `--font-sans`: `-apple-system, BlinkMacSystemFont, "Inter Variable", "Inter", system-ui, sans-serif`. Apple devices get San Francisco from the operating system. Everyone else gets Inter, self-hosted with the app. San Francisco files are never shipped.
- `--font-mono`: `ui-monospace, Menlo, Consolas, "Liberation Mono", monospace`.

**Text styles.** Each style is one token holding the CSS `font` shorthand (`--type-headline: 600 0.8125rem/1.3 var(--font-sans)`) plus a tracking token (`--type-headline-tracking`). Sizes switch by size class (§9.1): regular uses the macOS sizes from the round-1 desktop, compact uses the iOS sizes from the round-1 phone. Sizes below are px at the default text size; tokens store rem.

| Style | Regular size/line | Compact size/line | Weight | Used for |
|---|---|---|---|---|
| `large-title` | 30/36, −0.012em | 34/41, +0.005em | 700 | Page title |
| `title-1` | 24/30, −0.012em | 28/34 | 700 | Big numbers (money) |
| `title-2` | 17/22, −0.01em | 20/25 | 700 | Sheet titles; section heads on phone |
| `title-3` | 15/20, −0.005em | 17/22, −0.01em | 600 | Section heads on desktop; card heads on phone |
| `headline` | 13/17 | 15/20, −0.01em | 600 | Card and row titles |
| `body` | 13/17.5 | 17/22 | 400 | Default text |
| `callout` | 12.5/16 | 15/20 | 500 | Buttons, links |
| `subheadline` | 12/16 | 13/18 | 400 | Secondary lines, metadata |
| `footnote` | 11.5/15 | 13/18 | 400 | Tile details |
| `caption` | 11/14 | 12/15 | 600 | Sidebar group labels, badges |
| `caption-2` | 10/12 | 10/12 | 600 | Tab bar labels only |

**Rules:** sentence case; at most two weights inside one component; tabular figures (`font-variant-numeric: tabular-nums`) for numbers in data, times and counts; reading text (notes, assistant replies) limited to 75 characters per line.

### 5.7 Spacing and sizing

**Spacing scale** (ref tokens; the number is px at the default text size, the value is rem, so spacing scales with text size): 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64. Names: `--ref-space-2` through `--ref-space-64`. A ref token's value never changes to a different number; to use another value, point the role at another step.

**Spacing roles** (system tokens):

| Token | Regular | Compact | Use |
|---|---|---|---|
| `--gap-2xs` … `--gap-2xl` | 2, 4, 8, 12, 16, 24, 32 | same | Layout component gaps |
| `--page-inset-inline` | 24 | 16 | Page side padding |
| `--page-inset-start` | 20 | 8 | Space above the large title |
| `--page-inset-end` | 32 | 120 | Space below content (clears the phone tab bar) |
| `--gap-section` | 14 | 24 | Between page sections |
| `--gap-grid` | 12 | 10 | Between cards and tiles |

**Sizes** (system tokens):

| Token | Regular | Compact | Use |
|---|---|---|---|
| `--control-height-sm` | 24 | 32 | Small buttons |
| `--control-height-md` | 28 | 36 | Default buttons, sidebar items |
| `--control-height-lg` | 32 | 44 | Toolbar capsules, phone circle buttons |
| `--hit-min` | 24 | 44 | Minimum hit area; smaller visuals extend it with `::after` |
| `--icon-xs` / `sm` / `md` / `lg` / `xl` | 13 / 15 / 16 / 20 / 24 | same | Icon sizes |
| `--icon-stroke` | 1.75 | 1.75 | Outline icon stroke |
| `--symbol-sm` / `md` / `lg` / `xl` | 24 / 28 / 32 / 36 | same | Tinted icon squircles and circles |
| `--content-max` | 1280 | none | Max content width (my call) |

The compact column also applies to touch screens at any width (§9.1).

Chrome dimensions (sidebar width 216, inset 8, toolbar offset 14, tab bar height 62 and so on) are component tokens of the shell components (§7.4).

### 5.8 Elevation

| Token | Value | Use |
|---|---|---|
| `--shadow-color` | rgb(40 52 110 / .24); dark black at 55% | Base shadow color |
| `--shadow-glass` | `0 0 0 .5px var(--hairline), 0 10px 28px -16px var(--shadow-color)` | Content glass |
| `--shadow-float` | `0 0 0 .5px var(--hairline), 0 12px 32px -14px var(--shadow-color), 0 2px 6px -2px var(--shadow-color)` | Chrome |
| `--shadow-sheet` | `0 0 0 .5px var(--hairline), 0 30px 80px -20px rgb(0 0 0 / .55)` | Sheets, popovers |
| `--shadow-control` | `0 0 0 .5px var(--hairline), inset 0 .5px 0 var(--rim-hi)` | Capsule controls on glass |
| `--shadow-solid` | `inset 0 .5px 0 rgb(255 255 255 / .45), 0 4px 12px -4px` the solid's hue at 55% | Solid buttons |

### 5.9 Motion

Motion shows where something came from or went. It never decorates.

| Token | Value | Use |
|---|---|---|
| `--ease-standard` | cubic-bezier(.2, .8, .2, 1) | Enter, move, resize |
| `--ease-exit` | cubic-bezier(.4, 0, 1, 1) | Exit |
| `--ease-live` | cubic-bezier(.2, .6, .3, 1) | Live pulse |
| `--duration-press` | 120ms | Press feedback |
| `--duration-fast` | 150ms | Hover, small fades |
| `--duration-base` | 240ms | Sheets, popovers, page content |
| `--duration-slow` | 400ms | Large layout changes |
| `--duration-live` | 2400ms | Live pulse cycle |
| `--press-scale` | 0.97 | Pressed controls |

- **Live pulse**: only on live dots (running missions and the like). The dot's halo scales to 3.2× and fades over 2.4s.
- **Navigation**: same-document view transitions on Inertia visits. Content cross-fades; chrome stays put.
- **Reduce motion** (system setting or in-app): no scaling or sliding, no pulse; fades of up to 150ms remain. One block in `tokens/themes/motion.css`.

### 5.10 Iconography

- **Style**: outline glyphs on a 24-unit grid, round caps and joins, stroke `--icon-stroke`, color from `currentColor`. Outline only in version 1.
- **Source**: our own set, starting with the 38 glyphs from round 1 (`docs/design/mockups/round-1/_shared/icons.svg`). New glyphs are drawn to the same grid, or adapted from Lucide (ISC) and normalized to our stroke. Never SF Symbols.
- **Names are concepts, not shapes**: `missions`, `reviews`, `inbox` for modules; `plus`, `chevron-right`, `search` for generic actions. Swapping the glyph behind `missions` is one file.
- **Delivery**: a build step turns `packages/ui/src/icons/svg/*.svg` into one sprite referenced with `<use href>`, and generates the TypeScript `IconName` union, so an unknown icon name fails the type check.
- **Accessibility**: icons are decorative (`aria-hidden`) unless they stand alone; icon-only buttons must have a `label` prop (enforced by types).
- **Symbols**: a `Symbol` is a tinted squircle (or circle, in tiles) with a white glyph over a gradient of the hue: module identity. The hue comes from the module registry.
- **Brand mark**: Peak, the open A with a dot in place of the crossbar (§5.13). The app icon draws it white on the brand-gradient squircle.

### 5.11 Data visualization

- **Rings** (usage): 64px regular, 72px compact, stroke 7, round caps. Track `--fill-secondary`, value in a hue or tone, number in the center. Each ring is a `meter` with an accessible value.
- **Tracks and bars**: progress tracks 6px tall; segmented budget bars 8px tall with 2px gaps between segments; day strips 28px tall with 2px gaps between days.
- **Chart palette**: `--chart-1` to `--chart-8` = blue, teal, purple, orange, green, pink, indigo, yellow. One place to reorder. Money categories use the first four.
- **Single-series charts**: `--chart-mark` is the line and bar color of a chart with one series. It is the first chart color, a step brighter in dark so lines and bars reach 3:1 on glass. Line charts are 160px tall with a 2px line; bar charts 96px tall with 2px gaps; sparklines 48 by 14px.
- Charts use only chart, tone and text tokens.

### 5.12 Voice and naming

**Plain names (owner).** The UI never shows code names:

| Old (PHP app) | UI name |
|---|---|
| Campaigns | Missions |
| NEEDS YOU | Inbox, and "Needs you" on Overview |
| Copilot, CO-COMMANDER | Assistant |
| CVE and leaked-secret watch | Security |
| Docket, ACTIVE OPS | Tasks |
| T-MINUS | Deadlines (inside Tasks and Calendar) |
| Intel | Notes |
| Roster | People |
| Ledger | Money |
| Grid line | Power |
| Network | Internet |
| Convoy | Car |
| TrueNAS | Server |
| Vault | Backups |
| Uptime | Services |
| Manifest | Deferred. "Inventory" if it returns |
| MARSHAL, PATHFINDER, ARMORER, OVERWATCH | Plain role names, set in the Missions spec |

**Writing rules:**

- Sentence case everywhere, buttons and titles included.
- Buttons are verbs: "Approve and start", "Open review", "Reply". Never "OK" or "Submit".
- Numbers carry units. Recent events use relative time ("23 min ago"); deadlines use absolute time ("Wednesday 11:59 PM"). Currency, dates, durations and percentages go through one formatter module (`resources/js/lib/format.ts`).
- Empty states: one sentence on what will appear here, plus at most one action.
- Errors: what happened and what to do next. No blame. Error codes go in the details, not the headline.
- No exclamation marks.

### 5.13 Logo

The logo is Peak **(owner, 2026-12-08)**: an open A drawn as two strokes, with the live dot where the crossbar would be. The files, construction, colors, clear space and misuse rules are in `docs/design/logo/README.md`. This section covers only how the interface uses the logo.

- The interface never redraws the logo. The one-color mark comes from one component, `Logo`, which inlines it with `currentColor` so it follows the text color **(my call)**. Color versions and the app icon are used as image files.
- The favicon, touch icons and web app manifest icons are generated from the SVG files in `docs/design/logo/` at build time.
- The color mark for light backgrounds uses the same colors as `--brand-gradient`, so changing the brand gradient means regenerating the logo files as well. The brighter gradient for dark backgrounds exists only in the logo files and is not a token.

## 6. Architecture: one place for every value

### 6.1 Token tiers

```
ref tokens         literal values: palettes and scales        --ref-blue-light, --ref-space-14, --ref-radius-10
     ↓
system tokens      roles: what a value is for                 --accent, --text-secondary, --radius-control, --type-body
     ↓
component tokens   one component's knobs, on :root            --button-radius, --button-primary-radius
     ↓
private slots      inside one component stylesheet only       --_radius, --_bg
```

Rules:

1. **Colors, shadows and gradients live only in `tokens/ref.css`, `tokens/system.css` and `tokens/themes/`.** Component token files point at them and never hold a color literal. Component stylesheets contain no literals at all, only structural keywords and values (`0`, `100%`, `auto`, `1fr`, `none`, `inherit`, `currentColor`).
2. **Component stylesheets read only** their own component tokens, their private slots and system tokens. Never ref tokens.
3. **Component tokens are declared on `:root`** in `tokens/components/<name>.css`, defaulting to system tokens (or ref scale steps when no role fits). Themes can then override any of them without fighting specificity.
4. **Variants map component tokens into private slots; base rules read only slots.** That is what makes "primary button radius" a one-line change.
5. **Spacing, radius and type sizes come from the ref scales.** A value that isn't on a scale gets a new step in `tokens/ref.css` first, then is referenced. Dimensions that belong to one component (a dialog width, the sidebar width, a minimum column width) may be literals, in that component's token file only.
6. **Size-class differences live in token files** (system or component), never in component stylesheets.
7. **Pages and patterns contain no CSS values at all** (§6.5).

### 6.2 Worked example: primary button radius

`packages/ui/src/tokens/components/button.css`:

```css
@layer tokens {
  :root {
    /* Every button */
    --button-radius: var(--radius-control);
    --button-height: var(--control-height-md);
    --button-padding-inline: var(--ref-space-12);
    --button-font: var(--type-callout);

    /* Primary: solid accent, the one main action in a view */
    --button-primary-radius: var(--button-radius);
    --button-primary-bg: var(--accent-solid);
    --button-primary-fg: var(--accent-on);
    --button-primary-shadow: var(--shadow-solid);

    /* Tinted: card actions such as "Review plan" */
    --button-tinted-radius: var(--button-radius);
    --button-tinted-bg: var(--accent-tint);
    --button-tinted-fg: var(--accent-ink);

    /* Secondary: plain capsule on glass, such as "Later" */
    --button-secondary-radius: var(--button-radius);
    --button-secondary-bg: var(--material-inset);
    --button-secondary-fg: var(--text-primary);
    --button-secondary-shadow: var(--shadow-control);
  }
}
```

`packages/ui/src/components/Button/button.css`:

```css
@layer components {
  .a-button {
    /* Private slots: the base rule reads only these */
    --_radius: var(--button-secondary-radius);
    --_bg: var(--button-secondary-bg);
    --_fg: var(--button-secondary-fg);
    --_shadow: var(--button-secondary-shadow);

    display: inline-flex;
    align-items: center;
    gap: var(--gap-xs);
    block-size: var(--button-height);
    padding-inline: var(--button-padding-inline);
    border: 0;
    border-radius: var(--_radius);
    background: var(--_bg);
    color: var(--_fg);
    box-shadow: var(--_shadow);
    font: var(--button-font);
    transition: scale var(--duration-press) var(--ease-standard);

    &[data-variant="primary"] {
      --_radius: var(--button-primary-radius);
      --_bg: var(--button-primary-bg);
      --_fg: var(--button-primary-fg);
      --_shadow: var(--button-primary-shadow);
    }
    &[data-variant="tinted"] {
      --_radius: var(--button-tinted-radius);
      --_bg: var(--button-tinted-bg);
      --_fg: var(--button-tinted-fg);
      --_shadow: none;
    }
    &[data-pressed] { scale: var(--press-scale); }
    &[data-focus-visible] { outline: var(--focus-ring); outline-offset: var(--focus-ring-offset); }
  }
}
```

`packages/ui/src/components/Button/Button.tsx`:

```tsx
import { Button as AriaButton, type ButtonProps as AriaButtonProps } from 'react-aria-components';
import { Icon, type IconName } from '../../icons/Icon';

export type ButtonVariant = 'primary' | 'tinted' | 'secondary' | 'plain' | 'glass';

export interface ButtonProps extends Omit<AriaButtonProps, 'className' | 'style'> {
  variant?: ButtonVariant;
  size?: 'sm' | 'md' | 'lg';
  tone?: 'accent' | 'critical';
  icon?: IconName;
}

// Emits structure and data attributes only. All looks come from button.css and its tokens.
export function Button({ variant = 'secondary', size = 'md', tone = 'accent', icon, children, ...props }: ButtonProps) {
  return (
    <AriaButton {...props} className="a-button" data-variant={variant} data-size={size} data-tone={tone}>
      {icon && <Icon name={icon} />}
      {children}
    </AriaButton>
  );
}
```

A page:

```tsx
<Button variant="primary" onPress={approve}>Approve and start</Button>
```

To make primary buttons less round, edit one line in `tokens/components/button.css`:

```css
--button-primary-radius: var(--ref-radius-10);
```

Every primary button in the app, the gallery and the mockups changes. Widen the change by editing a higher tier instead: `--button-radius` changes every button, and `--radius-control` changes every capsule control.

### 6.3 Where do I change…

| I want to change… | Edit | File |
|---|---|---|
| Primary buttons' corner radius | `--button-primary-radius` | `tokens/components/button.css` |
| Every button's corner radius | `--button-radius` | `tokens/components/button.css` |
| Every capsule control (buttons, fields, search, segmented, tab bar) | `--radius-control` | `tokens/system.css` |
| Card corners | `--card-radius` | `tokens/components/card.css` |
| The default accent | `--accent*` | `tokens/system.css` |
| The other accent choices | `data-accent` blocks | `tokens/themes/accent.css` |
| What "critical" looks like | `--tone-critical-*` | `tokens/system.css` |
| The blue itself | `--ref-blue-*` | `tokens/ref.css` |
| Glass blur strength | `--material-blur` | `tokens/system.css` |
| Desktop body text | `--type-body` (regular block) | `tokens/system.css` |
| Sidebar width | `--sidebar-width` | `tokens/components/sidebar.css` |
| Icon stroke weight | `--icon-stroke` | `tokens/system.css` |
| The glyph for Missions | `missions.svg` | `packages/ui/src/icons/svg/` |
| Missions' icon or color | the Missions entry | `resources/js/domain/modules.ts` |
| The color of the "Building" stage | the stage map | `resources/js/domain/tones.ts` |
| Animation speed | `--duration-*` | `tokens/system.css` |

### 6.4 Files and cascade layers

The CSS entry declares the layer order once:

```css
@layer reset, tokens, base, layout, components, themes;
```

`themes` comes last so settings and fork themes override token defaults. Unlayered CSS is banned, because it would beat every layer.

```
packages/ui/                      workspace package @anaya/ui (my call)
  src/
    anaya-ui.css                  entry: layer order, then @imports in that order
    tokens/
      ref.css                     palettes and scales: the only literals
      system.css                  roles: color, type, space, size, radius, material, shadow, motion, z, focus
      media.css                   @custom-media size classes (compiled by Lightning CSS)
      components/                 one file per component: button.css, card.css, sidebar.css, ...
      themes/                     accent.css, appearance.css, transparency.css, contrast.css, motion.css, text-size.css
    styles/
      reset.css  base.css  layout.css
    components/
      Button/  Button.tsx  button.css  Button.gallery.tsx  Button.test.tsx
      ...
    icons/
      svg/*.svg  Icon.tsx  names.ts (generated)  sprite.svg (generated)
    index.ts                      public exports
  gallery/                        Vite app: component matrix, screens, mockups

resources/js/                     the Inertia app (path follows the Laravel Rust starter)
  pages/                          Inertia pages: compose patterns and components only
  patterns/                       domain compositions such as NeedsYouCard and MissionRow
  domain/                         modules.ts, tones.ts, shortcuts.ts
  lib/format.ts                   number, currency, date and relative-time formatters
```

### 6.5 What pages and patterns may do

- Compose components and layout components, and pass props.
- Nothing else visual: no `className`, no `style`, no CSS files or imports. Lint enforces it.
- When a page needs something the components can't express, the fix goes into `@anaya/ui`: a new prop, variant, layout option or component (§12.1). Never page CSS. **(my call)**

Components inside `@anaya/ui` may set custom properties from data (for example `style={{ '--_value': 0.62 }}` inside `ProgressRing`). That is the only legitimate `style` use.

### 6.6 Component contract

Every component in `@anaya/ui`:

1. Renders a root element with class `a-<name>`; inner parts use `a-<name>-<part>`.
2. Expresses variant, size and tone as data attributes (`data-variant`, `data-size`, `data-tone`). States come from RAC (`data-hovered`, `data-pressed`, `data-focus-visible`, `data-selected`, `data-disabled`, `data-open`, `data-invalid`) or ARIA (`aria-current`). No state classes.
3. Has one stylesheet (`<name>.css`) in `@layer components` that reads only its own tokens, private slots and system tokens.
4. Has one tokens file (`tokens/components/<name>.css`) declaring every knob on `:root`.
5. Exposes typed unions for variant, size, tone, icon and hue props; no `className` or `style` props.
6. Exports its option lists (for example `Button.options = { variant: [...], size: [...], tone: [...] }`) so the gallery and tests can enumerate every combination.
7. Has gallery entries for every option combination and state, in light, dark, Reduce transparency and Increase contrast, at regular and compact size. The gallery also shows each entry's rendered HTML, which is the contract for static HTML use.
8. Wraps RAC when it is interactive, so keyboard and screen reader behavior come from one place.

### 6.7 Mockups use the system

From round 2 on, mockups are **screens in the gallery app**, built from real components with fictional data (`packages/ui/gallery/screens/`), viewable at desktop and phone sizes in light and dark. They load the same tokens and components as the app, so a token change updates them too, and an approved mockup is already most of the production page. **(my call)**

Quick static HTML sketches are allowed for throwaway exploration. They link the built stylesheet (`@anaya/ui/styles.css`, which is `packages/ui/dist/anaya-ui.css`) and the sprite next to it (`dist/sprite.svg`), and use `a-*` classes. They never carry their own copy of component CSS.

Round-1 files stay as historical reference and are not updated.

### 6.8 Theming and settings

Settings → Appearance. Each setting maps to one attribute on `<html>` and a small block in `tokens/themes/`:

| Setting | Values | Mechanism |
|---|---|---|
| Appearance | System (default), Light, Dark | `<meta name="color-scheme">` content (`light dark`, `light`, `dark`); `:root` maps it to `color-scheme`; colors use `light-dark()` |
| Accent | Blue (default), Purple, Pink, Red, Orange, Yellow, Green, Graphite | `data-accent` points the five `--accent*` tokens at that hue |
| Text size | Smaller, Default, Larger, Largest | `data-text-size` sets the root font size to 93.75%, 100%, 112.5% or 125%; every size is in rem |
| Reduce transparency | Follow system (default), On | `prefers-reduced-transparency` or `data-transparency="reduced"` swaps glass for solids |
| Increase contrast | Follow system (default), On | `prefers-contrast: more` or `data-contrast="more"`: opaque secondary text, stronger separators and borders, solid materials |
| Reduce motion | Follow system (default), On | `prefers-reduced-motion` or `data-motion="reduced"` |

The server renders these attributes and the `color-scheme` meta into the root HTML from the user's saved settings, so the first paint is right with no flash and no blocking script. A change in Settings applies instantly on the client, then saves.

**Fork themes.** A theme is one CSS file in `@layer themes` that overrides system or component tokens. Example: a "square" theme sets `--radius-control: var(--ref-radius-8)`. Token names are public API: renaming or removing one is a breaking change, and the old name stays as an alias for one minor version.

## 7. Component catalog

The target catalog for version 1 of `@anaya/ui`. A component is built when a screen first needs it; build order steps 1 and 2 name the first ones (§14). "R1" marks components already visible in round 1. Every component follows the contract in §6.6.

### 7.1 Foundations

| Component | Purpose | Options |
|---|---|---|
| `Icon` | Glyph from the sprite (R1) | `name`, `size` (xs–xl) |
| `Text` | Every piece of text; applies a text style (R1) | `variant` (the 11 styles), `color` (primary, secondary, tertiary, link, a tone), `numeric`, `truncate`, `as` |
| `Symbol` | Tinted squircle or circle with a white glyph (R1) | `icon`, `hue`, `size` (sm–xl), `shape` (squircle, circle) |
| `Logo` | The one-color Peak mark in `currentColor` (§5.13) | `size`, `label` (when it stands alone) |
| `Badge` | Count (R1) | `tone` (neutral, critical) |
| `Dot` | Status or live indicator (R1) | `hue` or `tone`, `live` |
| `Avatar` | Person: initials or photo | `size` |
| `Separator` | Hairline divider (R1) | `inset` |
| `Kbd` | Keyboard shortcut label | none |
| `VisuallyHidden` | Screen-reader-only text | none |
| `Surface` | Material wrapper used by containers (R1) | `material` (clear, regular, thick, inset, solid) |

### 7.2 Actions

| Component | Purpose | Options |
|---|---|---|
| `Button` | Actions (R1). Tinted buttons are card actions. They sit on glass, never straight on the backdrop | `variant` (primary, tinted, secondary, plain, glass), `size` (sm, md, lg), `tone` (accent, critical), `icon`; icon-only form is a circle and requires `label` |
| `ToggleButton` | On/off action | same as Button |
| `Link` | Navigation inside text and "Show all" links (R1). The app wires RAC's `RouterProvider` to Inertia's router once at the root, so `Link` and menu items navigate without a reload while `@anaya/ui` never imports Inertia | `variant` (inline, standalone) |
| `MenuTrigger` + `Menu` | "More" and context menus (R1 "⋯") | sections, shortcuts, destructive items |
| `CheckCircle` | Complete a task in a list (R1) | none |

### 7.3 Inputs

| Component | Purpose |
|---|---|
| `TextField`, `TextArea`, `NumberField` | Text entry; bordered capsule or rounded field |
| `SearchField` | Search capsule (R1 toolbar); `variant` glass or inline |
| `Select`, `ComboBox` | Choose from a list |
| `DateTimeField`, `DateRangePicker` | Dates and times, in the user's time zone. `DateTimeField` takes `granularity` day or minute |
| `MonthGrid` | The month calendar of the Calendar screen: the month name with a Today button and previous and next arrows, the weekday names, then the weeks. It is React Aria's `Calendar`, so the arrow keys walk the days, Page Up and Page Down the months, and screen readers read each full date. A day shows up to three dots in the tone marks for what it holds, and their label ("2 deadlines, 1 task") is the day's description. Today has an accent ring, the selected day an accent fill, and days of the months around are muted and take no focus; weekends look like other days. Days are at least 44px tall on a phone. It sits on a card or a sheet, which is where its ring and dots reach 3:1 |
| `Checkbox`, `RadioGroup`, `Switch`, `Slider` | Standard choices |
| `SegmentedControl` | Two to five mutually exclusive views |
| `Form`, `FormSection`, `FormRow` | Grouped inset forms in the style of System Settings |
| `FilePicker` | Add files: a drop target with a "Choose files" button and the line "or drop them here". It takes a label, a description, the accepted types and an error, and hands the chosen or dropped files to `onSelect` without listing them. Keyboard and screen-reader users choose with the button or focus the drop target and paste. While files are dragged over it, its dashed border turns solid accent on a tinted fill |

`TextField`, `TextArea`, `NumberField`, `Select`, `Checkbox`, `Switch`, `SegmentedControl`, `DateTimeField`, `Form`, `FormSection` and `FormRow` are built. A field sits on a material: a card, a sheet, or the group a `FormSection` draws, which is opaque when it stands on the backdrop. `TextArea`, `NumberField` and `Select` take their field tokens from `TextField`'s, so a change to fields reaches all four, and the `Select` list takes the `Menu` row look. `DateTimeField` is React Aria's `DatePicker`: typed segments plus a button that opens a calendar on thick glass, like a menu. It takes `@internationalized/date` values, and a `ZonedDateTime` keeps its time zone. A `Switch` puts its label at the start of its row and the switch at the inline end, as in System Settings. A `SegmentedControl` goes on a card or a sheet, not on clear chrome glass, where its accent label would drop below 4.5:1 in dark.

### 7.4 Navigation and chrome

| Component | Purpose |
|---|---|
| `AppShell` | Backdrop, sidebar or tab bar, toolbar, content, sheet and toast hosts; switches by size class (§9) |
| `Sidebar`, `SidebarGroup`, `SidebarItem` | Floating glass sidebar with groups, badges, selection (R1) |
| `Toolbar`, `ToolbarGroup` | Floating glass capsules at the top right (R1) |
| `TabBar`, `Tab` | Floating glass tab bar on phone, with a separate search circle (R1) |
| `ScrollEdge` | Fades content under floating chrome once scrolled (R1) |
| `PageHeader` | Large title, subtitle and header actions (R1 "Good evening") |
| `Tabs` | In-page tabs |
| `Breadcrumbs` | Deep pages only |
| `CommandPalette` | ⌘K: search, jump to a section, run an action |

### 7.5 Containers

| Component | Purpose |
|---|---|
| `Card`, `CardHeader` | Regular-glass card with title, subtitle, "Show all" link and actions (R1) |
| `Section` | Page section heading with count and content (R1 "Needs you 3") |
| `Tile` | Status tile: symbol, label, value, detail (R1 Home tiles) |
| `MediaCard` | A gallery card that is one link, for a `Grid` of notes, files and photos: an image cover-cropped to a fixed aspect ratio, or a quiet panel with a symbol or a faded excerpt, then a title clamped to two lines, a subtitle and a footnote meta line. A `StatusLabel` or `Badge` sits in the top corner on an opaque chip, and `stacked` draws two layers under the card so a group reads as a stack. Cards are solid, not glass, so a long grid stays inside the blur budget (§5.3). The link's name starts with the title |
| `Carousel` | Horizontal snapping row on phone (R1 "Needs you" on phone) |
| `Disclosure` | Expandable section |
| `SplitView` | List and detail side by side (Inbox, Mail, Notes) |

### 7.6 Lists and data

| Component | Purpose |
|---|---|
| `List`, `ListRow` | Rows with leading symbol, icon or check; title and subtitle; trailing value, time, badge or chevron; separators (R1) |
| `GridList` | Selectable, keyboard-navigable rows |
| `Table` | Sortable tables (Money, Security) |
| `KeyValue` | Label and value pairs |
| `Timeline` | Activity over time (R1 "Recent") |
| `StepTrack` | Ordered stages with the current one marked (Plan → Build → Test → Review → Deliver) |
| `CodeBlock`, `DiffView` | Code and diffs (Reviews) |
| `Markdown` | Rendered notes and assistant replies |
| `Prose` | Long plain text, such as a note's body: it keeps line breaks, wraps long words, stays selectable and stops at a readable line length. `mono` sets it in the monospace font. Nothing in it is parsed as markup |
| `MediaFrame` | A preview of one file: an image scaled to fit under a height cap, a video with the browser's controls, or a PDF in a titled frame |

### 7.7 Feedback and status

| Component | Purpose |
|---|---|
| `ProgressBar` | Progress track (R1 mission progress) |
| `ProgressRing` | Usage ring (R1 Claude usage) |
| `Meter` | Segmented bar (R1 budget by category) |
| `DayStrip` | One thin bar per day for a service's daily status, oldest on the left and today on the right, with optional captions under the ends. Bars use the tone marks, and a day with no data yet uses a quiet fill. Screen readers get a labelled list with one item per day that reads the day's label, which is also its tooltip. The bars take no focus because they are not controls. It sits on a card, a sheet or a list row, which is where its bars reach 3:1. |
| `LineChart` | A time series: a line with a soft area, a dot on the latest reading, gridlines, dashed warning thresholds and shaded critical ranges such as outages. A gap in the readings breaks the line. Pointer, touch and arrow keys move a crosshair and a readout of time, value and range. Screen readers get one slider that reads each point, plus a short summary of the lowest, highest and latest readings, the thresholds and the ranges. |
| `BarChart` | Vertical bars as tall as their share of the largest value, such as energy by hour, with captions under the ends and the middle. A bar with no data is a quiet stub; a bar that needs attention is in the critical mark. Like `DayStrip` it is a labelled list, one tab stop that arrow keys walk, and the bar under the pointer or the focus shows its label. |
| `Sparkline` | A tiny trend line for a tile detail or a list row, in a tone or the chart mark. One image named by its label. |
| `Map` | Positions on OpenStreetMap tiles, drawn by Leaflet: a dot per position, or an arrow when it has a heading, in a state tone, with an optional breathing ring and a dashed breadcrumb trail. It fits the first positions once and never moves the view on later updates. It is a labelled region whose markers are named images with a tooltip on hover and focus. Dark appearance filters the tiles, reduce motion stops the ring, and Leaflet and its stylesheet load only when a map mounts. |
| `StatusLabel` | Dot plus text, such as "Building" with a live dot (R1) |
| `Spinner` | Indeterminate activity |
| `Skeleton` | Loading placeholder shaped like the content |
| `Banner` | Inline message: info, success, warning, critical |
| `Toast` | Transient message |
| `EmptyState` | Nothing here yet, plus one action |

### 7.8 Overlays

| Component | Purpose |
|---|---|
| `Sheet` | Modal task: centered on desktop, from the bottom on phone (R1 "Review plan") |
| `Alert` | Confirmation, especially for destructive actions |
| `Popover`, `Tooltip` | Anchored content and hints |

### 7.9 Conversation

| Component | Purpose |
|---|---|
| `MessageList`, `Message`, `Composer` | The Assistant: user and assistant messages, cards inside messages, input with attachments |

### 7.10 Layout

| Component | Purpose |
|---|---|
| `Page` | Page frame: insets, max width, container for queries |
| `Stack` | Vertical flow with a `gap` from the gap tokens |
| `Row` | Horizontal flow with wrap and alignment |
| `Grid` | Auto-fitting grid with a minimum item width (tiles, cards) |
| `Columns` | Explicit columns by ratio, collapsing on narrow containers (R1 Overview columns) |

## 8. Patterns and domain maps

### 8.1 Patterns

Domain compositions live in the app (`resources/js/patterns/`). They compose `@anaya/ui` components and contain no CSS. Examples from the Overview:

| Pattern | Built from |
|---|---|
| `NeedsYouCard` | Card, Symbol, Text, Button (tinted, secondary) |
| `MissionRow` | ListRow, Symbol, StatusLabel, ProgressBar, Text |
| `UsageRings` | ProgressRing × 3, Text, ListRow |
| `HomeTiles` | Grid, Tile |
| `BudgetSummary` | Text (title-1), Meter, List |
| `TodayList` | List, CheckCircle, Text |
| `ActivityList` | Timeline |
| `PlanSheet` | Sheet, List, Button |

When a pattern needs a look no component offers, that look becomes a component or variant first (§12.1).

### 8.2 Module registry

`resources/js/domain/modules.ts` holds one entry per module: id, UI name, icon, hue, sidebar group, route, badge source and an enabled flag (forks can switch modules off). The sidebar, tab bar, symbols, command palette and Settings all read it. Renaming a module, changing its icon or color, or hiding it is one edit.

### 8.3 Tone and hue maps

`resources/js/domain/tones.ts` maps domain states to tones and hues, one place each. Starting map:

- Mission stages: Building → blue and live; Testing → teal and live; Waiting for you → orange, tone warning; Delivered → green, tone success; Failed → red, tone critical.
- Severity: critical and high → critical; medium → warning; low → neutral.
- Task due dates: overdue or due today → critical; tomorrow → warning.
- Service and device status: up → success; degraded → warning; down → critical.

## 9. App shell and responsive behavior

### 9.1 Size classes

Defined once in `tokens/media.css` as custom media queries **(my call)**:

| Size class | Viewport width | Shell |
|---|---|---|
| Compact | below 700px | Floating glass tab bar (Overview, Inbox, Missions, Assistant, More) with a separate search circle. 34px large titles. Header actions as glass circles at the top right. "Needs you" as a horizontal carousel. Sheets rise from the bottom. 44px hit targets. Scroll edge behind the tab bar. |
| Medium | 700 to 1099px | Desktop chrome with the sidebar hidden by default; the sidebar button shows it floating over the content, and Esc or a click outside hides it. |
| Regular | 1100px and up | Floating glass sidebar (216px wide, inset 8px, radius 18). Toolbar capsules at the top right: Search (206px), New, More. Content scrolls under them with the scroll edge effect. Sheets centered, 520px wide by default. |

Type, control heights, radii, insets and hit sizes switch with the size class inside the token files. Component layouts reflow with **container queries** on their own width, never with viewport media queries, so a card behaves the same in a narrow column and on a phone.

**Touch is a second axis (my call).** On touch screens (`pointer: coarse`), type, control heights and hit sizes use the compact values at every width, while the layout still follows width. An iPad in landscape gets the sidebar layout with iOS text sizes and 44px targets, the way iPadOS does it. The touch media query is defined once in `tokens/media.css` next to the size classes.

### 9.2 Navigation

- Sidebar groups come from the module registry: Overview, Inbox, Assistant; then Engineering, Life and Home; Settings at the bottom.
- The current item has `aria-current="page"` and the selection style (§5.5).
- Browser back and forward work everywhere; every screen and sheet state that matters has a URL.
- The document title is "<Page> · Anaya".

### 9.3 Keyboard

Shortcuts are registered in one place (`resources/js/domain/shortcuts.ts`) and listed in the command palette. They must work in a normal browser tab, so they avoid combinations browsers keep for themselves (⌘N, ⌘T, ⌘W, ⌘L, ⌘1 to ⌘9) **(my call)**:

- ⌘K opens the command palette: search, go to any section, create a mission, note or task, open Settings.
- ⌘/ lists the shortcuts. ⌘↩ submits the current form or sheet. Esc closes the top overlay. Arrow keys move within lists and grids.
- No single-key shortcuts outside focused lists **(my call)**. The old app's single-key hotkeys collide with typing and screen reader keys (WCAG 2.1.4).

### 9.4 Where it runs (my call)

- **Desktop**: mainly a normal browser tab. It can also be installed as a web app.
- **Phone**: works in a Safari tab and installed to the Home Screen. Installed is the main phone mode, because web push on iOS requires it. The page uses `viewport-fit=cover` and the floating tab bar respects `env(safe-area-inset-*)`, so in a Safari tab it sits above Safari's own bottom toolbar.
- **No window controls in the sidebar.** The traffic lights in round 1 were mockup framing. The top of the sidebar holds the brand mark and the sidebar toggle.

### 9.5 Live updates

- Only live dots animate.
- Progress changes are announced through a polite live region, throttled.
- Lists never reorder under the pointer or keyboard focus.

## 10. Accessibility

Target: WCAG 2.2 AA.

- **Contrast**: text at least 4.5:1, UI parts and focus rings at least 3:1, on every material and the backdrop, in both appearances. Checked by the contrast test (§11). Where this departs from Apple is listed in §5.5.
- **Keyboard**: every action works from the keyboard; focus order follows the visual order; focus is always visible (`--focus-ring`: 3px solid `--accent-ink`, offset 2px); overlays trap focus and return it on close.
- **Target size**: at least 24×24px everywhere (2.5.8) and 44×44px in compact; smaller visuals extend their hit area.
- **Screen readers**: landmarks (navigation "Sections", main, complementary); one `h1` per page (the large title) and ordered headings; icon-only controls named (enforced by types); rings and meters expose values; toasts and progress use live regions.
- **Motion**: Reduce motion honored from the system and from Settings; nothing flashes.
- **Transparency and contrast**: Reduce transparency and Increase contrast honored from the system and from Settings; forced-colors mode (Windows High Contrast) shows borders and uses system colors.
- **Text**: sizes in rem; Text size setting; layouts reflow at 320px (1.4.10) and tolerate increased text spacing (1.4.12): no fixed heights on text containers.
- **Color**: never the only signal.
- **Pointer**: every drag has a click or keyboard alternative (2.5.7).
- **Authentication** (3.3.8): paste and password managers allowed; passkeys supported.
- **Internationalization**: logical CSS properties only (`margin-inline`, `inset-inline-start`), so a right-to-left locale works later; `lang` set on `<html>`.

## 11. Quality gates

These run in CI. Each one turns a rule in this document into a failing check.

| Gate | What it catches |
|---|---|
| Stylelint | Color, shadow and gradient literals outside `ref.css`, `system.css` and `themes/`; spacing and radius literals outside `ref.css`; any literal in a component stylesheet; `var(--ref-*)` outside `tokens/`; undefined custom properties; physical properties instead of logical ones; `!important`; CSS outside a declared layer; ID selectors; class names not matching `a-*` |
| TypeScript lint (oxlint or ESLint, whichever the starter uses) | `className` or `style` in app code; importing `react-aria-components` or `@anaya/ui` internals from the app; raw `<button>`, `<input>`, `<select>`, `<textarea>`, `<dialog>` or inline `<svg>` in app code |
| Type check | Unknown variant, size, tone, hue or icon names; icon-only buttons without `label` |
| Gallery coverage | A component option combination with no gallery entry |
| Visual regression | Playwright screenshots of the gallery and screens: light and dark, blue and one other accent, Reduce transparency, Increase contrast, regular and compact, mouse and touch |
| Accessibility | axe-core on every gallery entry and screen; keyboard tests for every interactive component |
| Contrast test | Every text and ink token over every material and the worst-case backdrop, both appearances: fails below 4.5:1 (text) or 3:1 (UI) |
| **Token propagation test** | The one-place guarantee. For each component token (radius, height, background) and key system tokens (accent, `--radius-control`, `--type-body`), set a sentinel value in a test theme, render the gallery, and assert every instance computes the sentinel. A component that bypasses its token fails. |
| Performance | Blurred surfaces in view per screen within budget (§5.3); CSS bundle size budget |

## 12. Governance

### 12.1 Decision flow for any UI need

1. **A component already does it?** Use it.
2. **Same component, different meaning?** Add a variant: tokens, slot mapping, gallery entries, tests.
3. **Something new?** Add a component to `@anaya/ui` following §6.6, with tokens, gallery entries and tests, then use it.
4. **A one-off look for one page?** Not allowed. Either the look has a meaning that can recur (so it becomes a variant), or the page uses the existing look.

### 12.2 Changing a value

Edit the token at the narrowest tier that matches the intent: a variant token for one variant, a component token for one component, a system token for a role everywhere. Never override a value lower down to "fix" one place.

A request that names a raw value ("make it #E5484D", "6px corners") still goes through the tiers: a new color becomes a ref token and is referenced from the right tier, and a size snaps to the scale or adds a step. The quality gates (§11) still apply. If the requested value fails one, such as contrast, use the closest value that passes and tell the owner the measured numbers; whether to change the gate is the owner's call, made in this document. Say which other places the edited token reaches.

### 12.3 Approval

- Changes to the design language (this document) or to system tokens need the owner's sign-off.
- New components and variants need a one-line reason in the pull request and gallery entries.
- Component token tweaks go through normal review.

### 12.4 Versioning

`@anaya/ui` follows semantic versioning. Renaming or removing a token, component or option is a breaking change. The changelog lists token changes. Deprecated tokens remain as aliases for one minor version.

### 12.5 Sources of truth

- This document: rules and design language.
- Token files: values.
- The gallery: how each component looks and behaves.

When they disagree, token files win for values and this document wins for rules; the disagreement is a bug to fix.

### 12.6 Review checklist

For every pull request that touches UI:

- [ ] Built from existing components, or new components and variants added to `@anaya/ui` with tokens, gallery entries and tests.
- [ ] No literals outside `tokens/`; no `className`, `style` or CSS in pages and patterns.
- [ ] The change sits at the right token tier (§12.2).
- [ ] Checked in light and dark, Reduce transparency and Increase contrast, regular and compact.
- [ ] Keyboard and screen reader checked; focus visible; targets large enough.
- [ ] Copy is sentence case with plain names, verbs on buttons, and units on numbers.
- [ ] Mockups, if any, are gallery screens or link the built stylesheet.

### 12.7 Agent skill

`.claude/skills/anaya-design/SKILL.md` brings this system into every coding-agent session that touches UI. It is a pointer and a checklist; this document remains the source of the rules.

## 13. Browser features

| Feature | Status | Use | Fallback |
|---|---|---|---|
| Custom properties, `@layer`, nesting, `:has()`, container size queries, `color-mix()`, `light-dark()`, `backdrop-filter`, `@property`, `inert`, `linear()` easing | Baseline | Core | None needed |
| Same-document view transitions | Baseline since 2025 | Navigation and sheet transitions | Instant change |
| `prefers-reduced-transparency` | Chromium only | Follow the system setting | The in-app setting |
| `@custom-media` | Not in browsers | Size classes | Compiled by Lightning CSS at build time |

Overlays (sheets, popovers, menus) use RAC's overlay system, not the native `popover` attribute or `<dialog>`, so behavior is the same everywhere.

## 14. Build order

Input for the implementation plan:

1. **Foundation.** Package scaffold; tokens (ref, system, media, themes); reset and base; layout components; `Icon` and the sprite build; `Text`; `Surface`; `Button`; `Card`; the gallery shell; lint rules; contrast and propagation tests. Exit check: changing `--button-primary-radius` visibly changes every primary button in the gallery, and the propagation test proves it.
2. **Shell and Overview.** `AppShell`, `Sidebar`, `Toolbar`, `SearchField`, `TabBar`, `ScrollEdge`, `PageHeader`, `Sheet`, `Menu`, and the components the Overview needs. Rebuild the round-1 Overview as a gallery screen, desktop and phone, with the round-1 fictional data. Exit check: side by side with round 1, the same or better, and axe-clean. The owner signs off this screen before step 3. **Built (2026-12-22):** the shell components and the rebuilt Overview are in the gallery as the screen named "Overview".
3. **Round 2 mockups as gallery screens**: a Mission page, Inbox, Assistant and Money, adding components as the screens need them. Each screen starts with a short content brief agreed with the owner (sections, fictional data, actions), like round 1's `content.md`. The owner reviews each screen in the gallery at desktop and phone sizes.
4. **App integration.** Inertia pages import `@anaya/ui`; settings persistence; server-rendered appearance attributes. This step joins the app plan, which is on hold. Until accounts exist, appearance settings live in a cookie so the server can still render them on first paint.

Step 2 also ships the built stylesheet: `npm run build -w @anaya/ui` writes `dist/anaya-ui.css` and `dist/sprite.svg`, and `@anaya/ui/styles.css` points at that file, so static sketches have something to link (§6.7).

Steps 1 to 3 need no backend and can start once this document is approved.

## 15. Decisions

### 15.1 Owner decisions

- Liquid Glass (round 1, Option B) is the locked direction.
- Modular design: components are reused, never copied, and any property changes in one place.
- Anaya is going open source.
- Apple-like look with plain names instead of code names.
- Scope buckets from the audit.
- Logo: Peak, chosen from five directions on 2026-12-08 (§5.13).
- License: MIT (2026-12-08).
- Build order: the design system package and its gallery come first (steps 1 to 3). The Laravel Rust app is scaffolded at step 4, when the framework is closer to stable (2026-12-08).

### 15.2 My calls (approved by the owner, 2026-12-08)

The owner approved all of these on 2026-12-08. Items 1 to 7 shape the foundation: changing them after build step 1 means rework. The rest are token values or small rules that can change later at low cost.

1. CSS-first design system over Tailwind with cva or CSS-in-JS (§4.2).
2. Three token tiers plus private slots, with component tokens on `:root` (§6.1).
3. Tailwind removed from the starter; layout via layout components (§4.2).
4. React Aria Components as the behavior layer (§4.3).
5. No CSS of any kind in pages and patterns (§6.5).
6. The design system as a workspace package, `packages/ui` (`@anaya/ui`) (§6.4).
7. Mockups from round 2 on are gallery screens built from real components (§6.7).
8. Desktop body text stays at 13px, as approved in round 1, with a Text size setting (§5.6, §6.8).
9. Contrast fixes that depart from Apple: darker secondary text, ink and solid colors, field borders, accent-ink focus ring and selection (§5.5).
10. Size class breakpoints at 700px and 1100px; content max width 1280px (§9.1, §5.7).
11. Blur budget: at most 16 blurred surfaces in view, never blur inside a card (§5.3).
12. Icons: our own set plus normalized Lucide glyphs, delivered as one sprite with typed names (§5.10).
13. Inter as the font for non-Apple devices (§5.6).
14. Keyboard: ⌘K command palette as the hub; no browser-reserved combinations; no single-key shortcuts outside focused lists (§9.3).
15. Module registry and tone maps as the only place for module identity and state colors (§8).
16. Touch screens get compact (iOS) type and control sizes at every width (§9.1).
17. Desktop runs mainly in a browser tab; phone mainly installed to the Home Screen, and still works in a Safari tab (§9.4).
18. One `Logo` component for the one-color mark in the interface; everything else uses the logo files (§5.13).

## 16. Left to the builder

- Gallery tooling: a custom Vite app, Storybook or Ladle, as long as every §11 gate runs in CI.
- Lint wiring: oxlint plugin or ESLint rule, and which Stylelint plugins implement §11.
- Small token value adjustments within the rules; the contrast test must still pass.
- The sprite build script and SVG optimization.
- Lightning CSS configuration in Vite.
- Fine-tuning motion curves and view transitions.
- How phone sheets snap to heights.
- npm or pnpm workspaces, per the starter.

## 17. Later

Not in version 1, open for future rounds:

- More backdrops (wallpaper choice in Settings).
- Filled icon variants for selected tabs.
- Continuous-curvature corners (`corner-shape: squircle`) where browsers support it.
- A right-to-left locale.
- Refraction effects behind a feature check.
