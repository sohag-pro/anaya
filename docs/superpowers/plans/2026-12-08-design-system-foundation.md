# Design system foundation implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build step 1 of the design system build order: the `@anaya/ui` package with its tokens, foundation components, gallery and quality gates, ending with proof that one token change reaches every primary button.

**Architecture:** An npm workspace at the repository root holds one package, `packages/ui`. Tokens are CSS custom properties in four tiers inside cascade layers, and Lightning CSS compiles the size-class custom media through Vite. React components wrap React Aria Components and emit only a class and data attributes. A small Vite app in `packages/ui/gallery` renders every option combination from each component's exported `options`. Vitest runs every test in Chromium (browser mode), so tests read real computed styles.

**Tech Stack:** Node 26, npm 11 workspaces, TypeScript 7.0.2, React 19.3.1, react-aria-components 1.23.0, Vite 8.4.2 with @vitejs/plugin-react 6.3.1 and Lightning CSS 1.33.0, Vitest 5.1.2 browser mode with @vitest/browser-playwright 5.1.2, Playwright 1.65.2 and vitest-browser-react 2.3.0, axe-core 4.14.1, svgo 4.1.0, @fontsource-variable/inter 5.3.1, Stylelint 18.2.0 with stylelint-plugin-logical-css 2.1.1, stylelint-value-no-unknown-custom-properties 6.1.1 and postcss-value-parser 4.2.0, oxlint 1.97.0, GitHub Actions.

**Spec:** `docs/design/design-system.md`, approved by the owner on 2026-12-08. This plan implements build order step 1 (§14). Each task names the spec sections it needs; read them before starting the task.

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
- Browsers: the current and previous major versions of Safari (macOS and iOS), Chrome, Edge and Firefox (§3). Lightning CSS targets come from the browserslist query `last 2 Chrome major versions, last 2 Edge major versions, last 2 Firefox major versions, last 2 Safari major versions, last 2 iOS major versions`.
- Fictional data only. Plain module names (§5.12). Sentence case, verbs on buttons, no exclamation marks.
- No Apple fonts, symbols, logos or other assets. Icons come from the round-1 set (§5.10).
- Every dependency allows an open-source release (§3).
- One logical change per commit, in Conventional Commits style. Docs use plain sentences, sentence-case headings and no em dashes (`CLAUDE.md`).

## Review Focus

1. **Largest text size (125%) or browser zoom.** Button labels and card titles grow with the text and stay whole, never clipped or overlapping (WCAG 1.4.4). Tests: Task 10 step 1, Task 11 step 1.
2. **Smaller text size (93.75%).** Small buttons shrink below 24px tall, so the hit area must still reach 24 by 24px, and 44 by 44px in compact (WCAG 2.5.8). Test: Task 10 step 1.
3. **Long unbroken strings** (a long URL, a long German word) in a card title or a button label. The card keeps its width and nothing spills sideways. Tests: Task 10 step 1, Task 11 step 1.
4. **Right-to-left** (`dir="rtl"`). Card header actions sit at the inline end, and a button's icon sits at the inline start. Tests: Task 10 step 1, Task 11 step 1.
5. **Forced colors** (Windows High Contrast). Glass surfaces and buttons lose their backgrounds, so each needs a visible system-color outline. Tests: Task 9 step 1, Task 10 step 1.

## Decisions this plan makes

The spec leaves these to the builder (§16), or they settle conflicts found while planning. The owner reviews them with this plan.

1. **oxlint, not ESLint.** typescript-eslint 8.75 supports TypeScript only below 6.1, and eslint-plugin-react does not support ESLint 10. oxlint 1.97 has `react/forbid-dom-props`, `react/forbid-component-props`, `react/forbid-elements` and `no-restricted-imports`, which cover §11.
2. **stylelint-value-no-unknown-custom-properties 6.1.1.** Version 7.0.0 declares the peer range `> 18`, which npm reads as 19 and up, so it refuses to install next to Stylelint 18.2. Version 6.1.1 declares `>=16`, installs, and works with Stylelint 18.2.
3. **A custom gallery app.** A small Vite app in `packages/ui/gallery`, not Storybook or Ladle (§16). It enumerates each component's `options`, needs no extra framework, and its pages render inside the Vitest tests.
4. **Generated icon files are committed.** `icons/sprite.svg` and `icons/names.ts` are in git, and CI fails when they are stale, so a fresh clone type-checks without a build step.
5. **svgo keeps `stroke="none"`.** svgo's default preset strips `stroke="none"` from the filled parts of a glyph, and the sprite inherits `stroke: currentColor` from the icon's CSS, so every filled dot would gain an outline. The build turns off `removeUselessStrokeAndFill` and `removeUnknownsAndDefaults`.
6. **How Surface composes.** A glass container puts `a-surface` and `data-material` on its own root next to its own class (`class="a-surface a-card"`). Surface owns `background-color`, `backdrop-filter`, `box-shadow` and the `::before` rim light, and declares them directly in `.a-surface[data-material="…"]` blocks. Those selectors have specificity (0,2,0), so they beat any component base rule (0,1,0) whatever the file order, and because Surface uses no `--_` slots, it never collides with the slots of the component it shares an element with. This is the one deliberate exception to "base rules read only slots". The container owns shape, spacing and layout and never declares those four properties. Surface's `position` and `border-radius` defaults sit in `:where()` so containers override them.
7. **`--radius-inset` is computed on each Surface.** A root token cannot follow nesting, because a custom property resolves where it is declared. `surface.css` declares `--radius-inset: max(var(--radius-min), calc(var(--nest-radius) - var(--nest-inset)))` on every Surface, containers set `--nest-radius` and `--nest-inset`, and children use `var(--radius-inset)`. §5.4 names those two as system-tier context variables; they have no root value, because only containers set them. A bare Surface sets `--nest-inset` from `--surface-nest-inset` (`0px`): a unitless `0` is invalid next to a length inside `calc()`, and a component stylesheet cannot hold `0px`. `--radius-symbol` arrives with `Symbol` in step 2.
8. **Contrast fixes.** Checked the way §10 words it (every material and the backdrop), some approved colors fail: inks placed straight on the backdrop in light mode, two solids under white labels, and accent inks on the selected sidebar row in dark mode. Task 5 ships the closest passing values below, found with the §5.5 method (move OKLCH lightness only), and updates the §5.5 table. Indigo and the hues, tints and tones not listed keep their values.

   | Token | Approved | Ships | Worst ratio after |
   |---|---|---|---|
   | `--selection-fill`, dark | white at 15% | white at 10% | 4.53 (secondary text) |
   | blue ink, light / dark | #005CC3 / #8CBEFF | #005BC2 / #94C2FF | 4.55 / 4.53 |
   | green ink, light | #007329 | #006E27 | 4.57 |
   | green solid | #008B17 | #018917 | 4.57 |
   | orange ink, light | #925301 | #8D5002 | 4.54 |
   | red ink, dark | #FF9284 | #FFA99C | 4.52 |
   | purple ink, light / dark | #902FBC / #DC9FFF | #8F2EBB / #E0ABFF | 4.55 / 4.53 |
   | teal ink, light | #036C7D | #026879 | 4.57 |
   | yellow ink, light | #7C6202 | #755C01 | 4.53 |
   | pink ink, dark | #FF8D96 | #FFA8AD | 4.54 |
   | mint ink, light | #046F6A | #016A65 | 4.58 |
   | mint solid | #008780 | #03847D | 4.56 |
   | brown ink, light | #795C37 | #765934 | 4.59 |
   | gray ink, light / dark | #616166 / #BCBCC1 | #5E5E63 / #BFBFC4 | 4.57 / 4.54 |

9. **Increase contrast values.** §6.8 names the effect but not the numbers. With `data-contrast="more"` or `prefers-contrast: more`: materials switch to their solid versions; `--text-secondary` becomes opaque, `light-dark(rgb(60 60 67), rgb(235 235 245))`; `--separator` becomes `light-dark(rgb(60 60 67 / .36), rgb(255 255 255 / .28))`; `--hairline` becomes `light-dark(rgb(0 0 0 / .30), rgb(255 255 255 / .30))`; `--field-border` becomes `light-dark(#6E6E73, #AEAEB2)`.
10. **Solid materials.** §5.3 asks for "97% to 100% opaque" versions. Each solid is its glass color at 97%: clear `light-dark(rgb(255 255 255 / .97), rgb(38 42 74 / .97))`, regular `light-dark(rgb(255 255 255 / .97), rgb(27 30 54 / .97))`, thick `light-dark(rgb(250 251 255 / .97), rgb(30 33 58 / .97))`. Inset keeps its values.
11. **Visual regression and the performance gate (blur budget and CSS bundle size) move to step 2.** Step 1 in §14 names lint, contrast and propagation. Screenshot baselines need the step 2 screens, the blur budget is counted per screen, and a bundle budget needs the step 2 components to set it. axe and gallery coverage run in this plan.
12. **Tracking.** Where the §5.6 table gives no tracking for a size, tracking is 0.
13. **Button hover** adds a wash layer, `--hover-layer: linear-gradient(var(--fill-quaternary) 0 0)` (system), on top of the variant's background. **Solid button shadows** come in two system tokens: `--shadow-solid` uses the accent hue and `--shadow-solid-critical` uses red.
14. **Icon size in context.** An `Icon` without a `size` prop reads `--icon-context-size`, which `tokens/components/icon.css` declares on `:root` as `var(--icon-size-md)`. Containers such as `Button` set it from their own token, so the icon size inside a button is one token.
15. **The root `package.json` grows at step 4.** It becomes the Laravel Rust app's `package.json` then, and step 4 merges the starter's dependencies and scripts into it.

## File structure

```
package.json                      private workspace root: scripts and lint tooling
package-lock.json
.nvmrc                            26
.gitignore                        adds __screenshots__/
stylelint.config.mjs              §11 CSS gate, with per-file overrides
.oxlintrc.json                    §11 TypeScript gate for gallery and app code
tools/stylelint/anaya.mjs         local rules: layered, no-ref-tokens, no-bare-numbers, scale-literals
tools/stylelint/anaya.test.mjs    node:test cases for the CSS gate
tools/oxlint/rules.test.mjs       node:test cases for the TypeScript gate
tools/oxlint/fixtures/            forbidden.tsx (must fail) and allowed.tsx (must pass)
.github/workflows/ci.yml
packages/ui/
  package.json                    @anaya/ui; exports ".", "./styles.css", "./gallery"
  tsconfig.json
  vite.config.ts                  gallery app: root gallery/, React, Lightning CSS
  vitest.config.ts                merges vite.config.ts; Chromium browser mode
  scripts/build-icons.mjs         svg/*.svg -> sprite.svg + names.ts; --check mode
  src/
    anaya-ui.css                  entry: layer order, font, imports in order
    index.ts                      public exports
    gallery.ts                    gallery kit (also exported as @anaya/ui/gallery)
    settings.ts                   accents, text sizes, applySettings (§6.8 contract)
    tones.ts                      tones list and Tone type
    tokens/ref.css system.css media.css
    tokens/components/            layout.css icon.css text.css surface.css button.css card.css
    tokens/themes/                appearance.css accent.css text-size.css transparency.css contrast.css motion.css
    styles/reset.css base.css layout.css
    layout/                       Page.tsx Stack.tsx Row.tsx Grid.tsx Columns.tsx layout.gallery.tsx layout.test.tsx
    icons/                        svg/*.svg Icon.tsx icon.css names.ts sprite.svg Icon.gallery.tsx Icon.test.tsx
    components/Text/              Text.tsx text.css Text.gallery.tsx Text.test.tsx
    components/Surface/           Surface.tsx surface-root.ts surface.css Surface.gallery.tsx Surface.test.tsx
    components/Button/            Button.tsx button.css Button.gallery.tsx Button.test.tsx
    components/Card/              Card.tsx CardHeader.tsx card.css Card.gallery.tsx Card.test.tsx
  gallery/                        index.html main.tsx App.tsx ComponentPage.tsx entries.ts url.ts
  test/
    setup.ts                      loads anaya-ui.css; resets attributes and emulation after each test
    css.ts                        probes, color parsing, media and touch emulation
    contrast.ts                   luminance, contrast ratio, compositing, closestPassing
    a11y.ts                       expectNoAxeViolations
    fixtures/                     toolchain.css toolchain-media.css
    toolchain.test.tsx tokens.test.ts themes.test.ts contrast.test.ts gallery.test.tsx propagation.test.tsx
    types.check.tsx               @ts-expect-error cases; part of the type check
```

Each task appends its files to `src/anaya-ui.css` and its public names to `src/index.ts`. The entry's final import order is: the font, `tokens/media.css`, `tokens/ref.css`, `tokens/system.css`, the component token files, the theme files, `styles/reset.css`, `styles/base.css`, `styles/layout.css`, `icons/icon.css`, then the component stylesheets. Every file wraps its own rules in its layer; `media.css` holds only `@custom-media` rules.

---

### Task 1: Workspace, toolchain and gallery kit

Read first: §6.4, §6.6, §13, §16.

**Files:**
- Create: `package.json`, `package-lock.json`, `.nvmrc`, `packages/ui/package.json`, `packages/ui/tsconfig.json`, `packages/ui/vite.config.ts`, `packages/ui/vitest.config.ts`, `packages/ui/gallery/index.html` (placeholder page), `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`, `packages/ui/src/gallery.ts`, `packages/ui/test/setup.ts`, `packages/ui/test/css.ts`, `packages/ui/test/fixtures/toolchain.css`, `packages/ui/test/fixtures/toolchain-media.css`
- Modify: `.gitignore` (add `__screenshots__/`)
- Test: `packages/ui/test/toolchain.test.tsx`, `packages/ui/src/gallery.test.ts`

**Interfaces:**
- Produces, in `packages/ui/src/gallery.ts`:
  - `type OptionLists = Readonly<Record<string, readonly string[]>>`
  - `type Combo<O extends OptionLists> = { -readonly [K in keyof O]: O[K][number] }`
  - `combinations<O extends OptionLists>(options: O): Combo<O>[]` (cartesian product; the first key varies slowest; `{}` gives `[{}]`)
  - `comboKey(combo: Readonly<Record<string, string>>): string` (`key=value` pairs sorted by key, joined with `,`; `''` for `{}`)
  - `interface GalleryEntry<O extends OptionLists = OptionLists> { name: string; options: O; render(combo: Combo<O>): ReactNode; extras?: readonly { label: string; render(): ReactNode }[]; onBackdrop?: boolean }`
  - `defineGallery<O extends OptionLists>(entry: GalleryEntry<O>): GalleryEntry<O>`
- Produces, in `packages/ui/test/css.ts`:
  - `resolve(value: string, property = 'color', read = property): string` (sets `property: value` on a throwaway probe element in `body` and returns the computed `read` property, so `resolve('var(--type-body)', 'font', 'font-size')` gives the body size)
  - `interface Rgba { r: number; g: number; b: number; a: number }` and `parseColor(css: string): Rgba` (accepts `rgb()`, `rgba()` and `color(srgb r g b / a)`, which is how Chromium reports `color-mix()` results; throws on anything else)
  - `emulateMedia(features: Record<string, string>): Promise<void>` (CDP `Emulation.setEmulatedMedia`)
  - `emulateTouch(on: boolean): Promise<void>` (CDP `Emulation.setTouchEmulationEnabled` with `maxTouchPoints: 5`; this flips `pointer: coarse`)
  - `setScheme(scheme: 'light' | 'dark'): void` (sets `color-scheme` on `<html>` inline, for token tests that run before Task 4)
  - `tokenNames(css: string): string[]` (custom property names declared in a stylesheet's source text)
- Produces scripts. Root: `npm test`, `npm run typecheck`, `npm run gallery`. Package: `dev`, `build`, `test`, `typecheck`.

- [ ] **Step 1: Create the workspace files**

Root `package.json`: `"private": true`, `"type": "module"`, `"license": "MIT"`, `"workspaces": ["packages/*"]`, and scripts `gallery` (`npm run dev -w @anaya/ui`), `test` (`npm test -w @anaya/ui` for now; Task 2 prepends the tool tests), `typecheck` (`npm run typecheck -w @anaya/ui`). `.nvmrc` holds `26`.

`packages/ui/package.json`: name `@anaya/ui`, `"version": "0.1.0"`, `"private": true`, `"type": "module"`, `"license": "MIT"`, `"sideEffects": ["**/*.css"]`, exports `{ ".": "./src/index.ts", "./styles.css": "./src/anaya-ui.css", "./gallery": "./src/gallery.ts" }`. Scripts: `dev` = `vite`, `build` = `vite build`, `test` = `vitest run`, `typecheck` = `tsc -p tsconfig.json`. Dependencies: `react-aria-components`, `@fontsource-variable/inter`. Peer dependencies: `react` and `react-dom` `^19.3.0`. Dev dependencies, at the Tech Stack versions: `react`, `react-dom`, `@types/react`, `@types/react-dom`, `typescript`, `vite`, `@vitejs/plugin-react`, `vitest`, `@vitest/browser-playwright`, `playwright`, `vitest-browser-react`, `lightningcss`, `browserslist`, `svgo`, `axe-core`. Install with `npm install` from the root, then run `npx playwright install chromium`.

`packages/ui/tsconfig.json`: `target` `es2024`, `lib` `["es2024", "dom", "dom.iterable"]`, `module` `esnext`, `moduleResolution` `bundler`, `jsx` `react-jsx`, `strict`, `noEmit`, `verbatimModuleSyntax`, `isolatedModules`, `noUncheckedIndexedAccess`, `skipLibCheck`, `types` `["vite/client", "@vitest/browser-playwright"]`; include `src`, `gallery`, `test`, `vite.config.ts`, `vitest.config.ts`.

These two configs were checked in a scratch project with these exact versions. Lightning CSS compiles `@custom-media` only when `targets` is set, so keep the targets line.

```ts
// packages/ui/vite.config.ts
import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import browserslist from 'browserslist';
import { browserslistToTargets } from 'lightningcss';
import { defineConfig } from 'vite';

const browsers =
  'last 2 Chrome major versions, last 2 Edge major versions, last 2 Firefox major versions, last 2 Safari major versions, last 2 iOS major versions';

export default defineConfig({
  root: fileURLToPath(new URL('./gallery', import.meta.url)),
  plugins: [react()],
  css: {
    transformer: 'lightningcss',
    lightningcss: { targets: browserslistToTargets(browserslist(browsers)), drafts: { customMedia: true } },
  },
  build: { cssMinify: 'lightningcss', outDir: '../dist/gallery', emptyOutDir: true },
});
```

```ts
// packages/ui/vitest.config.ts
import { fileURLToPath } from 'node:url';
import { playwright } from '@vitest/browser-playwright';
import { defineConfig, mergeConfig } from 'vitest/config';
import viteConfig from './vite.config';

export default mergeConfig(viteConfig, defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  test: {
    include: ['src/**/*.test.{ts,tsx}', 'test/**/*.test.{ts,tsx}'],
    setupFiles: ['test/setup.ts'],
    browser: {
      enabled: true,
      provider: playwright(),
      headless: true,
      viewport: { width: 1280, height: 800 },
      instances: [{ browser: 'chromium' }],
    },
  },
}));
```

`src/anaya-ui.css` starts as the layer statement alone: `@layer reset, tokens, base, layout, components, themes;`. `src/index.ts` starts as `export {};`.

`test/setup.ts` imports `../src/anaya-ui.css`. After each test it removes `data-accent`, `data-text-size`, `data-transparency`, `data-contrast`, `data-motion`, `dir` and `style` from `<html>`, removes any `meta[name="color-scheme"]` and `style[data-test]` elements the test added, resets CDP emulation (empty media features, touch off) and calls `page.viewport(1280, 800)`.

- [ ] **Step 2: Write the failing tests**

`test/fixtures/toolchain-media.css` defines `@custom-media --compact-metrics (width < 700px), (pointer: coarse);`. `test/fixtures/toolchain.css` imports it, then in `@layer components` gives `.a-probe` `font-size: 13px`, `color: light-dark(rgb(0 92 195), rgb(140 190 255))` and, nested, `@media (--compact-metrics) { font-size: 17px; }`; in `@layer themes` it maps the color-scheme meta the way Task 4 will (`:root { color-scheme: light dark }` and `:root:has(meta[name="color-scheme"][content="dark"]) { color-scheme: dark }`).

`test/toolchain.test.tsx` imports the fixture and defines two local helpers: `probe()` appends a `div.a-probe` to `body`, and `addMeta(name, content)` appends a `<meta>` to `head`.

```tsx
test('custom media from an imported file switch by width and by touch', async () => {
  const el = probe();
  expect(getComputedStyle(el).fontSize).toBe('13px');
  await page.viewport(390, 844);
  expect(getComputedStyle(el).fontSize).toBe('17px');
  await page.viewport(1280, 800);
  await emulateTouch(true);
  expect(getComputedStyle(el).fontSize).toBe('17px');
});

test('light-dark() follows the color-scheme meta', () => {
  const el = probe();
  expect(getComputedStyle(el).color).toBe('rgb(0, 92, 195)');
  addMeta('color-scheme', 'dark');
  expect(getComputedStyle(el).color).toBe('rgb(140, 190, 255)');
});

test('parseColor reads the formats Chromium reports', () => {
  expect(parseColor('rgb(0, 92, 195)')).toEqual({ r: 0, g: 92, b: 195, a: 1 });
  expect(parseColor('rgba(255, 255, 255, 0.62)')).toEqual({ r: 255, g: 255, b: 255, a: 0.62 });
  const mixed = parseColor(resolve('color-mix(in srgb, rgb(0 122 255) 10%, transparent)'));
  expect(mixed.g).toBeCloseTo(122, 0);
  expect(mixed.a).toBeCloseTo(0.1, 3);
});
```

`src/gallery.test.ts`:

```ts
test('combinations is the cartesian product, first key slowest', () => {
  expect(combinations({ variant: ['a', 'b'], size: ['s', 'm'] } as const)).toEqual([
    { variant: 'a', size: 's' }, { variant: 'a', size: 'm' },
    { variant: 'b', size: 's' }, { variant: 'b', size: 'm' },
  ]);
  expect(combinations({})).toEqual([{}]);
});
test('comboKey sorts keys', () => {
  expect(comboKey({ variant: 'primary', size: 'md' })).toBe('size=md,variant=primary');
  expect(comboKey({})).toBe('');
});
```

- [ ] **Step 3: Run the tests and watch them fail**

Run: `npm test`
Expected: FAIL, because `gallery.ts` and the `test/css.ts` helpers do not exist yet.

- [ ] **Step 4: Implement `gallery.ts` and `test/css.ts`** with the signatures in Interfaces.

- [ ] **Step 5: Run the tests and the type check**

Run: `npm test && npm run typecheck`
Expected: 5 tests pass in Chromium; `tsc` prints nothing.

- [ ] **Step 6: Commit**

```bash
git add package.json package-lock.json .nvmrc .gitignore packages/ui
git commit -m "build(ui): scaffold the @anaya/ui workspace and gallery kit"
```

### Task 2: Lint rules

Read first: §6.1, §6.5, §10 (logical properties), §11 (Stylelint and TypeScript lint rows).

**Files:**
- Create: `stylelint.config.mjs`, `tools/stylelint/anaya.mjs`, `.oxlintrc.json`, `tools/oxlint/fixtures/forbidden.tsx`, `tools/oxlint/fixtures/allowed.tsx`
- Modify: `package.json` (dev dependencies `stylelint`, `stylelint-plugin-logical-css`, `stylelint-value-no-unknown-custom-properties@6.1.1`, `postcss-value-parser`, `oxlint`; scripts)
- Test: `tools/stylelint/anaya.test.mjs`, `tools/oxlint/rules.test.mjs`

**Interfaces:**
- Produces root scripts: `lint:css` = `stylelint "packages/**/*.css"`, `lint:ts` = `oxlint packages`, `lint` = both, `test:tools` = `node --test "tools/**/*.test.mjs"`, and `test` becomes `npm run test:tools && npm test -w @anaya/ui`.
- Produces Stylelint rules in `tools/stylelint/anaya.mjs` (one module exporting an array of `stylelint.createPlugin(...)` plugins):
  - `anaya/layered`: at the top level of a file only `@layer`, `@import`, `@custom-media`, `@charset` and comments may appear. Any other rule or at-rule there is reported.
  - `anaya/no-ref-tokens`: reports `var(--ref-*)`. Turned off for `packages/ui/src/tokens/**` through an override.
  - `anaya/no-bare-numbers`: reports unitless numbers other than `0` and `1` in declaration values, custom properties included.
  - `anaya/scale-literals`: option is an array of regex strings; reports a non-zero length (`px`, `rem`, `em` and the other length units) inside any custom property whose name matches one of them.
- Produces the file groups every later task lints against:
  - **strict** (component stylesheets): `packages/ui/src/components/**/*.css`, `packages/ui/src/icons/*.css`, `packages/ui/src/styles/*.css`
  - **component tokens**: `packages/ui/src/tokens/components/*.css`
  - **system tokens**: `packages/ui/src/tokens/system.css`, `packages/ui/src/tokens/themes/*.css`
  - **ref**: `packages/ui/src/tokens/ref.css` (no literal limits)

- [ ] **Step 1: Write the failing CSS gate tests**

`tools/stylelint/anaya.test.mjs` imports the real `stylelint.config.mjs` and calls `stylelint.lint({ code, codeFilename, config })` with made-up file names, so each case meets the override that matches its path. A row passes when its expected rule is among the warnings; a `none` row passes only with zero warnings:

| File name | Code | Expected rule |
|---|---|---|
| `packages/ui/src/components/X/x.css` | `.a-x { color: currentColor; }` at the top level | `anaya/layered` |
| same | `@media (width > 1px) { .a-x {} }` at the top level | `anaya/layered` |
| `packages/ui/src/tokens/media.css` | `@custom-media --compact (width < 700px);` | none |
| `packages/ui/src/components/X/x.css` | `@layer components { .a-x { color: #fff; } }` | `color-no-hex` |
| same | `... { color: red; }` | `color-named` |
| same | `... { background: linear-gradient(red, blue); }` | `function-disallowed-list` |
| same | `... { margin-inline: 4px; }` | `unit-disallowed-list` |
| same | `... { scale: .97; }` | `anaya/no-bare-numbers` |
| same | `... { flex: 1; opacity: 0; inline-size: 100%; color: transparent; }` | none |
| same | `... { padding: var(--ref-space-4); }` | `anaya/no-ref-tokens` |
| same | `... { margin-left: 0; }` | `logical-css/require-logical-properties` |
| same | `... { color: currentColor !important; }` | `declaration-no-important` |
| same | `@layer components { #x {} }` | `selector-max-id` |
| same | `@layer components { .x {} }` | `selector-class-pattern` |
| same | `@layer components { .a-x { color: var(--nope); } }` | `csstools/value-no-unknown-custom-properties` |
| `packages/ui/src/tokens/components/x.css` | `@layer tokens { :root { --x-radius: 6px; } }` | `anaya/scale-literals` |
| same | `@layer tokens { :root { --x-width: 216px; --x-padding-inline: var(--ref-space-12); } }` | none |
| same | `@layer tokens { :root { --x-bg: #fff; } }` | `color-no-hex` |
| `packages/ui/src/tokens/system.css` | `@layer tokens { :root { --gap-sm: 8px; } }` | `anaya/scale-literals` |
| same | `@layer tokens { :root { --type-body-tracking: -0.01em; --material-blur: 24px; --accent: #007AFF; } }` | none |

- [ ] **Step 2: Write the failing TypeScript gate tests**

`tools/oxlint/fixtures/forbidden.tsx` uses `className` and `style` on a `<div>`, `className` on a component, each of `<button>`, `<input>`, `<select>`, `<textarea>`, `<dialog>` and `<svg>`, and imports `react-aria-components`, `@anaya/ui/src/components/Button/Button` and `../../packages/ui/src/index`. `allowed.tsx` imports `@anaya/ui`, `@anaya/ui/styles.css` and `@anaya/ui/gallery` and renders `<Button variant="primary">Approve and start</Button>`. `tools/oxlint/rules.test.mjs` runs `npx oxlint -c .oxlintrc.json --format json <file>` through `execFileSync` (for `forbidden.tsx` the exit code is non-zero, so read `stdout` from the thrown error), parses the JSON and asserts that every forbidden line carries its expected code: `react(forbid-dom-props)` on the two `div` props, `react(forbid-component-props)` on the component prop, `react(forbid-elements)` on each of the six elements, and `eslint(no-restricted-imports)` on each of the three imports. `allowed.tsx` must produce zero diagnostics.

- [ ] **Step 3: Run the tests and watch them fail**

Run: `npm run test:tools`
Expected: FAIL, because neither config exists.

- [ ] **Step 4: Write `stylelint.config.mjs` and `tools/stylelint/anaya.mjs`**

Base rules for every file: `anaya/layered`, `anaya/no-ref-tokens`, `declaration-no-important`, `selector-max-id: 0`, `selector-class-pattern: ['^a-[a-z0-9]+(-[a-z0-9]+)*$', { resolveNestedSelectors: true }]`, `logical-css/require-logical-properties`, `logical-css/require-logical-keywords`, `logical-css/require-logical-units`, and `csstools/value-no-unknown-custom-properties` with `importFrom: globSync('packages/ui/src/tokens/**/*.css')` (`globSync` from `node:fs`). `ignoreFiles`: `**/node_modules/**`, `**/dist/**`, `packages/ui/test/fixtures/**`. Overrides:

```js
const COLOR_FUNCTIONS = ['rgb', 'rgba', 'hsl', 'hsla', 'hwb', 'lab', 'lch', 'oklab', 'oklch', 'color', 'color-mix', 'light-dark',
  'linear-gradient', 'radial-gradient', 'conic-gradient', 'repeating-linear-gradient', 'repeating-radial-gradient', 'repeating-conic-gradient'];
const NON_PERCENT_UNITS = ['px', 'rem', 'em', 'ex', 'ch', 'lh', 'rlh', 'vw', 'vh', 'vi', 'vb', 'vmin', 'vmax', 'dvh', 'svh', 'lvh', 'dvw',
  'svw', 'lvw', 'dvi', 'dvb', 'svi', 'svb', 'lvi', 'lvb', 'cqi', 'cqb', 'cqw', 'cqh', 'cqmin', 'cqmax', 'pt', 'pc', 'cm', 'mm', 'in', 'q',
  'ms', 's', 'deg', 'rad', 'turn', 'grad', 'dpi', 'dppx', 'x'];
// overrides:
{ files: STRICT, rules: { 'color-no-hex': true, 'color-named': 'never', 'function-disallowed-list': [...COLOR_FUNCTIONS, 'url'],
  'unit-disallowed-list': NON_PERCENT_UNITS, 'anaya/no-bare-numbers': true } },
{ files: ['packages/ui/src/tokens/components/*.css'], rules: { 'color-no-hex': true, 'color-named': 'never',
  'function-disallowed-list': COLOR_FUNCTIONS, 'anaya/scale-literals': ['-(radius|gap|font)$', '-(padding|margin|inset)(-|$)'] } },
{ files: ['packages/ui/src/tokens/system.css', 'packages/ui/src/tokens/themes/*.css'],
  rules: { 'anaya/scale-literals': ['^--(space|gap|page-inset|radius|nest)-', '^--type-(?!.*-tracking$)'] } },
{ files: ['packages/ui/src/tokens/**/*.css'], rules: { 'anaya/no-ref-tokens': null } },
```

The local rules parse values with `postcss-value-parser` and report through `stylelint.utils.report`.

- [ ] **Step 5: Write `.oxlintrc.json`**

Plugins `typescript`, `react`, `import`; `categories: { correctness: "error" }`; `ignorePatterns: ["**/dist/**"]`. One override applies the page rules (§6.5, §11) to gallery and app code:

```json
{
  "files": ["packages/ui/gallery/**/*.{ts,tsx}", "packages/ui/src/**/*.gallery.tsx", "resources/js/**/*.{ts,tsx}", "tools/oxlint/fixtures/**/*.{ts,tsx}"],
  "rules": {
    "react/forbid-dom-props": ["error", { "forbid": ["className", "style"] }],
    "react/forbid-component-props": ["error", { "forbid": ["className", "style"] }],
    "react/forbid-elements": ["error", { "forbid": [
      { "element": "button", "message": "Use Button from @anaya/ui." },
      { "element": "input", "message": "Use a field from @anaya/ui." },
      { "element": "select", "message": "Use Select from @anaya/ui." },
      { "element": "textarea", "message": "Use TextArea from @anaya/ui." },
      { "element": "dialog", "message": "Use Sheet or Alert from @anaya/ui." },
      { "element": "svg", "message": "Use Icon from @anaya/ui." }
    ] }],
    "no-restricted-imports": ["error", {
      "paths": [{ "name": "react-aria-components", "message": "Only @anaya/ui imports React Aria." }],
      "patterns": [
        { "group": ["@anaya/ui/**", "!@anaya/ui/styles.css", "!@anaya/ui/gallery"], "message": "Import components from @anaya/ui." },
        { "group": ["**/src/**"], "message": "Import @anaya/ui by name, as the app does." }
      ]
    }]
  }
}
```

These patterns were checked against oxlint 1.97: `@anaya/ui/*` misses deep paths, `@anaya/ui/**` catches them, and `**/src/**` catches relative imports into `src/`.

- [ ] **Step 6: Run the tests and both linters**

Run: `npm run test:tools && npm run lint`
Expected: every case passes; both linters report no problems on the repository.

- [ ] **Step 7: Commit**

```bash
git add package.json package-lock.json stylelint.config.mjs .oxlintrc.json tools
git commit -m "build: add Stylelint and oxlint gates for the design system"
```

### Task 3: Tokens: ref, system and media

Read first: §5.2 to §5.9, §5.11, §6.1, §6.4, §9.1, §10.

**Files:**
- Create: `packages/ui/src/tokens/media.css`, `packages/ui/src/tokens/ref.css`, `packages/ui/src/tokens/system.css`
- Modify: `packages/ui/src/anaya-ui.css` (font and the three imports)
- Test: `packages/ui/test/tokens.test.ts`

**Interfaces:**
- Produces in `media.css`, the only place a breakpoint number appears:

```css
@custom-media --compact (width < 700px);
@custom-media --medium (700px <= width < 1100px);
@custom-media --regular (width >= 1100px);
@custom-media --touch (pointer: coarse);
@custom-media --compact-metrics (--compact), (--touch);
```

- Produces ref names (all in `@layer tokens { :root { … } }`): `--ref-white`, `--ref-black`; for each of the 12 hues in §5.5, `--ref-<hue>-light`, `--ref-<hue>-dark`, `--ref-<hue>-ink-light`, `--ref-<hue>-ink-dark`, and `--ref-<hue>-solid` (none for yellow); `--ref-backdrop-base-light` and `-dark`, `--ref-backdrop-1-light` to `--ref-backdrop-4-dark` (§5.5 backdrop colors in the order listed); `--ref-space-<n>` for the §5.7 scale plus a new step `--ref-space-120` (7.5rem, for `--page-inset-end` in compact; §6.1 rule 5); `--ref-radius-3` to `--ref-radius-26` and `--ref-radius-capsule` (px, §5.4); `--ref-font-size-<px>` for 10, 11, 11_5, 12, 12_5, 13, 15, 17, 20, 24, 28, 30, 34 and `--ref-line-height-<px>` for 12, 14, 15, 16, 17, 17_5, 18, 20, 22, 25, 30, 34, 36, 41, all in rem (px divided by 16; an underscore stands for the decimal point).
- Produces every system token named in §5.2 to §5.9 and §5.11, with these naming and placement decisions:
  - Hue forms: `--hue-<h>`, `--ink-<h>`, `--solid-<h>` (yellow: `var(--hue-yellow)`), `--tint-<h>` = `light-dark(color-mix(in srgb, <light hue> 10%, transparent), color-mix(in srgb, <dark hue> 20%, transparent))`.
  - Accent: `--accent`, `--accent-ink`, `--accent-solid`, `--accent-on` (`var(--ref-white)`), `--accent-tint`, pointing at blue.
  - Tones: `--tone-<t>-hue|ink|solid|tint` for neutral (gray), info (blue), success (green), warning (orange), critical (red).
  - Materials: `--material-clear|regular|thick|inset`, `--material-clear-solid|regular-solid|thick-solid` (Decision 10), `--material-blur` (24px), `--material-blur-thick` (40px), `--material-saturate` (175%), `--material-filter` = `blur(var(--material-blur)) saturate(var(--material-saturate))`, `--material-filter-thick` likewise with the thick blur.
  - Rim: `--rim-hi|mid|lo`, `--rim-gradient` = `linear-gradient(170deg, var(--rim-hi), var(--rim-lo) 34%, var(--rim-lo) 68%, var(--rim-mid))`, `--rim-mask` = `linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0)`.
  - Backdrop: `--backdrop-base` and `--backdrop-1` to `--backdrop-4` (each a `light-dark()` of its ref pair), and `--backdrop`, the round-1 stack: `radial-gradient(62% 72% at 8% 4%, var(--backdrop-1) 0%, transparent 64%), radial-gradient(52% 62% at 96% 6%, var(--backdrop-2) 0%, transparent 62%), radial-gradient(70% 70% at 86% 104%, var(--backdrop-3) 0%, transparent 64%), radial-gradient(58% 58% at 12% 102%, var(--backdrop-4) 0%, transparent 62%), var(--backdrop-base)`.
  - Brand: `--brand-gradient` = `linear-gradient(140deg, var(--ref-indigo-dark), var(--ref-blue-dark) 55%, var(--ref-teal-dark))`.
  - Shadows: §5.8, plus `--shadow-solid` and `--shadow-solid-critical` (Decision 13), whose colored part is `color-mix(in srgb, <hue> 55%, transparent)`.
  - Hover: `--hover-layer` = `linear-gradient(var(--fill-quaternary) 0 0)` (Decision 13), next to `--hover-fill` and `--selection-fill`.
  - Focus: `--focus-ring` = `3px solid var(--accent-ink)`, `--focus-ring-offset` = `2px`. Forced colors: `--forced-outline` = `1px solid CanvasText`.
  - Z: `--z-content` 0, `--z-chrome` 100, `--z-overlay` 200, `--z-modal` 300, `--z-notice` 400.
  - Type: `--type-<style>` = `<weight> var(--ref-font-size-N)/var(--ref-line-height-M) var(--font-sans)` and `--type-<style>-tracking` for the 11 styles in §5.6 (Decision 12).
  - Radii: `--radius-sheet`, `--radius-card`, `--radius-panel`, `--radius-row`, `--radius-control`, `--radius-indicator`, `--radius-min`. `--radius-inset` belongs to Surface (Decision 7).
- Produces the size-class switch: the regular values are the defaults, and two blocks nested in `:root` hold the rest. `@media (--compact)` switches layout values: `--radius-card`, `--page-inset-inline|start|end`, `--gap-section`, `--gap-grid`, `--content-max`. `@media (--compact-metrics)` switches metrics: the 11 `--type-*` styles and their tracking, `--control-height-*`, `--hit-min`.
- Units: spacing, type, control heights, icon and symbol sizes in rem; radii, `--hit-min`, `--content-max`, blur, focus ring and shadows in px.

- [ ] **Step 1: Write the failing test**

`test/tokens.test.ts`:

```ts
const systemCss = (await import('../src/tokens/system.css?raw')).default;

test('every system token resolves', () => {
  const root = getComputedStyle(document.documentElement);
  for (const name of tokenNames(systemCss)) expect(root.getPropertyValue(name).trim(), name).not.toBe('');
});

test('every color token is a real color', () => {
  const colors = tokenNames(systemCss).filter((n) =>
    /^--(hue|ink|solid|tint|accent|tone|text|fill|chart)-|^--(accent|separator|hairline|field-border|selection-fill|hover-fill|shadow-color|scrim|backdrop-base)$|^--backdrop-\d$|^--material-(clear|regular|thick|inset)(-solid)?$|^--rim-(hi|mid|lo)$/.test(n));
  for (const name of colors) expect(resolve(`var(${name})`, 'background-color'), name).not.toBe('rgba(0, 0, 0, 0)');
});
```

Then a table-driven test reads lengths through probes (`resolve('var(--control-height-md)', 'block-size')`, and `resolve('var(--type-body)', 'font', 'font-size')` or `'line-height'` for type), in three states. The expected values come from §5.6 and §5.7:

| Token | 1280 wide | 390 wide | 1280 wide with touch |
|---|---|---|---|
| `--type-body` size / line | 13px / 17.5px | 17px / 22px | 17px / 22px |
| `--type-large-title` size / line | 30px / 36px | 34px / 41px | 34px / 41px |
| `--control-height-sm` / `-md` / `-lg` | 24 / 28 / 32px | 32 / 36 / 44px | 32 / 36 / 44px |
| `--hit-min` | 24px | 44px | 44px |
| `--radius-card` | 22px | 26px | 22px |
| `--page-inset-inline` | 24px | 16px | 24px |
| `--page-inset-end` | 32px | 120px | 32px |
| `--gap-grid` | 12px | 10px | 12px |
| `--content-max` | 1280px | none | 1280px |

More tests:
- Colors pinned by §5.5 and Decision 10: `--text-primary` is `rgb(0, 0, 0)`, and `rgb(255, 255, 255)` after `setScheme('dark')`; `--material-regular` is `rgba(255, 255, 255, 0.62)`; `--field-border` is `rgb(133, 133, 137)`.
- Rem scaling: with `<html>` at `font-size: 125%`, `--type-body` is 16.25px, `--control-height-md` is 35px, and `--hit-min` stays 24px.
- Inter is self-hosted: `document.fonts` holds a face named `Inter Variable`, and `document.fonts.check('13px "Inter Variable"')` is true after `document.fonts.load(...)`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/tokens.test.ts`
Expected: FAIL, because the token files do not exist.

- [ ] **Step 3: Write `media.css`, `ref.css` and `system.css`, and import them**

Add to `anaya-ui.css`, after the layer statement: `@import "@fontsource-variable/inter/wght.css" layer(base);`, then `./tokens/media.css`, `./tokens/ref.css`, `./tokens/system.css`.

- [ ] **Step 4: Run the tests and the CSS gate**

Run: `npm test -w @anaya/ui -- test/tokens.test.ts && npm run lint:css`
Expected: PASS; Stylelint clean.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/src/tokens packages/ui/src/anaya-ui.css packages/ui/test/tokens.test.ts
git commit -m "feat(ui): add ref, system and size-class tokens"
```

### Task 4: Themes and the settings contract

Read first: §5.3 (fallback), §5.5 (accent), §5.9 (reduce motion), §6.8.

**Files:**
- Create: `packages/ui/src/tokens/themes/appearance.css`, `accent.css`, `text-size.css`, `transparency.css`, `contrast.css`, `motion.css`; `packages/ui/src/settings.ts`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/test/themes.test.ts`

**Interfaces:**
- Produces in `src/settings.ts`, exported from `index.ts`:
  - `accents = ['blue', 'purple', 'pink', 'red', 'orange', 'yellow', 'green', 'graphite'] as const` and `type Accent`
  - `textSizes = ['smaller', 'default', 'larger', 'largest'] as const` and `type TextSize`
  - `type Appearance = 'system' | 'light' | 'dark'`
  - `interface UiSettings { appearance: Appearance; accent: Accent; textSize: TextSize; reduceTransparency: boolean; increaseContrast: boolean; reduceMotion: boolean }`
  - `applySettings(settings: UiSettings, doc?: Document): void`: writes the `color-scheme` meta (`light dark`, `light` or `dark`, creating it if missing) and sets or removes `data-accent` (removed for blue), `data-text-size` (removed for default), `data-transparency="reduced"`, `data-contrast="more"` and `data-motion="reduced"` on `<html>`. Step 4 of the build order renders the same attributes on the server.
- Produces the theme blocks, all in `@layer themes`:
  - appearance: `:root { color-scheme: light dark }`, and `:root:has(meta[name="color-scheme"][content="light"])` / `[content="dark"]` set `light` / `dark`.
  - accent: `:root[data-accent="<a>"]` points the five accent tokens at that hue's forms; graphite uses gray; yellow sets `--accent-on: var(--ref-black)`.
  - text size: `:root[data-text-size="smaller|larger|largest"] { font-size: 93.75% | 112.5% | 125% }`.
  - transparency: the solid swap (`--material-clear|regular|thick` take their `-solid` versions; `--material-filter` and `--material-filter-thick` become `none`) under `:root[data-transparency="reduced"]`, under `@media (prefers-reduced-transparency: reduce)` and under `@supports not (backdrop-filter: blur(1px))`.
  - contrast: under `:root[data-contrast="more"]` and `@media (prefers-contrast: more)`, the solid swap plus the Decision 9 values.
  - motion: under `:root[data-motion="reduced"]` and `@media (prefers-reduced-motion: reduce)`: `--press-scale: 1`, and `--duration-base` and `--duration-slow` set to `var(--duration-fast)`.
- §5.3 asks for one block, but a media query cannot share a block with an attribute selector, so each trigger gets its own copy in the same file, and the tests below prove the copies match.

- [ ] **Step 1: Write the failing test**

`test/themes.test.ts`, using `applySettings` wherever it can:
- For each accent, each of the five accent tokens resolves to the same color as the matching hue token (`--accent-solid` equals `--solid-purple` for purple, and graphite matches gray). For yellow, `--accent-on` resolves to `rgb(0, 0, 0)`.
- Appearance: `light` with the system in dark (`emulateMedia({ 'prefers-color-scheme': 'dark' })`) gives a black `--text-primary`; `dark` gives white; `system` follows the emulated system.
- Text size: smaller, default, larger and largest give a root font size of 15, 16, 18 and 20px and a `--type-body` size of 12.1875, 13, 14.625 and 16.25px, while `--hit-min` stays 24px.
- Transparency: `reduceTransparency: true` and `emulateMedia({ 'prefers-reduced-transparency': 'reduce' })` each turn `--material-regular` into `rgba(255, 255, 255, 0.97)` and `--material-filter` into `none`, and produce identical values for all five material tokens.
- Contrast: `increaseContrast: true` and `emulateMedia({ 'prefers-contrast': 'more' })` produce identical values; `--text-secondary` alpha is 1 in both appearances; materials are solid.
- Motion: `reduceMotion: true` and `emulateMedia({ 'prefers-reduced-motion': 'reduce' })` give `--press-scale` 1 (read through `opacity`) and `--duration-base` 150ms (read through `transition-duration` as `0.15s`).

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/themes.test.ts`
Expected: FAIL, because `settings.ts` does not exist.

- [ ] **Step 3: Write the six theme files and `settings.ts`, and import them** in the order listed in the File structure section.

- [ ] **Step 4: Run the tests and the CSS gate**

Run: `npm test -w @anaya/ui && npm run lint:css`
Expected: PASS; Stylelint clean.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/src packages/ui/test/themes.test.ts
git commit -m "feat(ui): add theme blocks and the settings contract"
```

### Task 5: Contrast gate and color fixes

Read first: §5.3, §5.5 (including how inks and solids were derived), §10, §11 (contrast row), Decision 8.

**Files:**
- Create: `packages/ui/test/contrast.ts`
- Modify: `packages/ui/src/tokens/ref.css`, `packages/ui/src/tokens/system.css` (`--selection-fill`), `docs/design/design-system.md` (§5.5 table and selection line)
- Test: `packages/ui/test/contrast.test.ts`

**Interfaces:**
- Produces in `test/contrast.ts`:
  - `luminance(c: Rgba): number` (WCAG relative luminance)
  - `contrastRatio(a: Rgba, b: Rgba): number`
  - `composite(fg: Rgba, bg: Rgba): Rgba` (source-over on an opaque background)
  - `closestPassing(hex: string, direction: 'darker' | 'lighter', passes: (c: Rgba) => boolean): string`: steps OKLCH lightness by 0.001 in the given direction, lowers chroma when a step leaves the sRGB gamut, and returns the first color that passes. This is the seed method §5.5 says lives with the contrast test; use it when a hue is added or changed.

- [ ] **Step 1: Write the failing test**

For each appearance (light, dark) and each mode (default, `reduceTransparency`, `increaseContrast`), build the surfaces from resolved tokens, never from copied literals:
- `backdrop`: `--backdrop-base` and `--backdrop-1` to `--backdrop-4` (the worst case of the gradient is one of these at full strength)
- `clear`, `regular`, `thick`: each material composited over each backdrop color
- `inset`: `--material-inset` over each `regular` surface
- `selection`: `--selection-fill` over each `clear` surface (the selected sidebar row)

Then collect every failure as `'<appearance> <mode> <token> on <surface>: <ratio>'` and finish with `expect(failures).toEqual([])`, so one run lists them all:
- `--text-primary` and `--text-secondary` (composited when translucent) at least 4.5 on every surface, selection included.
- Each of the 12 `--ink-<h>` and the five `--tone-<t>-ink` at least 4.5 on backdrop, clear, regular, thick and inset, and on their own `--tint-<h>` composited over clear, regular, thick and inset.
- For each accent (set with `applySettings`): `--accent-ink` at least 4.5 on every surface, selection included, and on `--accent-tint`; `--accent-on` on `--accent-solid` at least 4.5.
- `--text-on-solid` on each `--solid-<h>` except yellow at least 4.5; `--ref-black` on `--hue-yellow` at least 4.5 in both appearances.
- `--field-border` at least 3 on clear, regular, thick and inset (fields never sit on the bare backdrop). The focus ring uses `--accent-ink`, which the 4.5 check above already covers.
- `--text-tertiary` is exempt: §5.5 keeps it for disabled text and decorative glyphs only.

Add a unit test: `closestPassing('#808080', 'darker', (c) => contrastRatio(c, white) >= 4.5)` returns a gray whose ratio against white is at least 4.5 and below 4.6.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/contrast.test.ts`
Expected: FAIL. The failures are the Decision 8 tokens: light inks on the backdrop, green and mint solids under white labels, and dark accent inks and secondary text on the selected row.

- [ ] **Step 3: Apply the Decision 8 values** in `ref.css` and set the dark `--selection-fill` to white at 10%.

- [ ] **Step 4: Run the test**

Run: `npm test -w @anaya/ui -- test/contrast.test.ts`
Expected: PASS. If a ratio differs from Decision 8 by more than 0.02, stop and report the numbers before you change any value.

- [ ] **Step 5: Commit the gate and the fixes**

```bash
git add packages/ui/test/contrast.ts packages/ui/test/contrast.test.ts packages/ui/src/tokens
git commit -m "test(ui): add the contrast gate and raise failing inks and solids"
```

- [ ] **Step 6: Update the spec**

In `docs/design/design-system.md` §5.5, put the shipped values in the hue table, change the dark selection fill from 15% to 10%, and add one sentence under the table: the contrast test checks every material, the inset material, the selected row and the bare backdrop; the values above pass it.

```bash
git add docs/design/design-system.md
git commit -m "docs: record the contrast fixes in the design system"
```

### Task 6: Reset, base and layout components

Read first: §5.7, §6.5, §7.10, §9.1, §10 (reflow, text spacing).

**Files:**
- Create: `packages/ui/src/styles/reset.css`, `base.css`, `layout.css`; `packages/ui/src/tokens/components/layout.css`; `packages/ui/src/layout/Page.tsx`, `Stack.tsx`, `Row.tsx`, `Grid.tsx`, `Columns.tsx`, `layout.gallery.tsx`; `packages/ui/test/a11y.ts`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/layout/layout.test.tsx`

**Interfaces:**
- Produces `expectNoAxeViolations(root: Element): Promise<void>` in `test/a11y.ts` (axe-core with the `region` rule off, since components render outside landmarks in tests).
- Produces, exported from `index.ts`:
  - `gaps = ['2xs', 'xs', 'sm', 'md', 'lg', 'xl', '2xl', 'section', 'grid'] as const`, `type Gap` (mapped to `--gap-2xs` … `--gap-2xl`, `--gap-section`, `--gap-grid`)
  - `Page({ children }: { children: ReactNode })`: `<div class="a-page">`, a container for queries (`container-type: inline-size`); `Page.options = {}`
  - `Stack({ gap = 'md', align = 'stretch', as = 'div', children })`, with `align: 'start' | 'center' | 'end' | 'stretch'` and `as: 'div' | 'section' | 'ul' | 'ol'` (`ul` and `ol` get `role="list"`); `Stack.options = { gap: gaps }`
  - `Row({ gap = 'sm', align = 'center', justify = 'start', wrap = false, as = 'div', children })`, with `align: 'start' | 'center' | 'end' | 'baseline' | 'stretch'` and `justify: 'start' | 'center' | 'end' | 'between'`; `Row.options = { gap: gaps }`
  - `Grid({ min = 'md', gap = 'grid', children })`, `min: 'sm' | 'md' | 'lg'`; `Grid.options = { min: ['sm', 'md', 'lg'] }`
  - `Columns({ ratio = '1:1', children })`, `ratio: '1:1' | '2:1' | '1:2' | '3:2' | '1:1:1'`; `Columns.options = { ratio: [...] }`
  - Root classes `a-page`, `a-stack`, `a-row`, `a-grid` and `a-columns`; data attributes `data-gap`, `data-align`, `data-justify`, `data-wrap`, `data-min`, `data-ratio`. The default value of each prop reads the component token (`gap="md"` on a Stack reads `--stack-gap`), so the Task 13 propagation test can reach every token.
- Produces layout tokens: `--page-max-inline-size: var(--content-max)`, `--page-padding-inline`, `--page-padding-start` and `--page-padding-end` (from the `--page-inset-*` roles), `--stack-gap: var(--gap-md)`, `--row-gap: var(--gap-sm)`, `--grid-gap: var(--gap-grid)`, `--grid-min-sm|md|lg: 10rem | 15rem | 20rem`, `--columns-gap: var(--gap-grid)`, `--columns-min: 18rem`.
- Layout method:
  - Grid: `repeat(auto-fill, minmax(min(100%, var(--_min)), 1fr))`.
  - Columns: wraps each child in `<div class="a-columns-column">` with `style={{ '--_grow': n }}` (§6.5 allows this inside `@anaya/ui`) and uses `flex: var(--_grow) 1 0` with `min-inline-size: min(100%, var(--columns-min))` in a wrapping flex row. `layout.css` declares `--_grow: 1` on the column, so the lint knows the slot and the inline value overrides it. Columns collapse when the container gets narrow, with no breakpoint literal and no container query.

- [ ] **Step 1: Write the failing test**

`layout.test.tsx`:
- Stack: row-gap is 12px by default, 16px with `gap="lg"`, and with `gap="section"` 14px at 1280 and 24px at 390.
- Row: `justify="between"` gives `justify-content: space-between`; `wrap` gives `flex-wrap: wrap`.
- Grid: `min="md"` with four children in a 1000px-wide parent puts all four in one row, each at least 240px wide.
- Columns: `ratio="2:1"` in a 900px parent makes the first column twice the second, within 1px; in a 500px parent both are 500px wide (stacked).
- Page: padding-inline 24px and max-inline-size 1280px at 1280; padding-inline 16px and padding-block-end 120px at 390.
- Base: `body` uses the `--type-body` size and `--text-primary` color, `html` keeps a 16px font size, and the `html` background-image is the backdrop; tabbing (`userEvent.tab()`) to a `div` with `tabIndex={0}` gives it a 3px solid outline.
- Reflow (WCAG 1.4.10): at a 320px viewport, a Page holding a two-column `Columns` and a `Grid` causes no horizontal scroll (`document.documentElement.scrollWidth <= 320`).
- `expectNoAxeViolations` passes on a Page holding a Stack of Rows.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/layout`
Expected: FAIL, because the components do not exist.

- [ ] **Step 3: Write `reset.css`, `base.css`, `layout.css` and the layout token file**

- `reset.css` (`@layer reset`): border-box sizing, zero margins on `body`, headings, `p`, `figure`, `blockquote`, `dl`, `dd`; zero margin and padding on lists, and `list-style: none` for `[role="list"]`; `font: inherit` and `color: inherit` on form controls; `display: block` and `max-inline-size: 100%` on media.
- `base.css` (`@layer base`): `html` gets `background: var(--backdrop)` with `background-attachment: fixed`, `min-block-size: 100%` and `text-size-adjust: 100%`, and never a font size, because rem units resolve against it and the text size theme owns it; `body` gets `font: var(--type-body)`, its tracking and `color: var(--text-primary)`; `:focus-visible` gets the focus ring tokens; `code, kbd, pre, samp` get `--font-mono`; `pre` wraps with `overflow-wrap: anywhere`.

- [ ] **Step 4: Write the five components, `layout.gallery.tsx` and the exports**

The gallery file default-exports an array of five `defineGallery` entries, one per component. Children are plain text items such as `One`, `Two` and `Three`, because no styled components exist yet.

- [ ] **Step 5: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run lint && npm run typecheck`
Expected: PASS; both linters clean; no type errors.

- [ ] **Step 6: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add reset, base and layout components"
```

### Task 7: Icon and the sprite build

Read first: §5.10, §7.1 (`Icon`), Decisions 4, 5 and 14.

**Files:**
- Create: `packages/ui/src/icons/svg/*.svg` (38 files), `packages/ui/scripts/build-icons.mjs`, `packages/ui/src/icons/sprite.svg` and `names.ts` (generated), `packages/ui/src/icons/Icon.tsx`, `icon.css`, `Icon.gallery.tsx`; `packages/ui/src/tokens/components/icon.css`; `packages/ui/test/types.check.tsx`
- Modify: `packages/ui/package.json` (scripts `icons`, `icons:check`), root `package.json` (`icons:check` = `npm run icons:check -w @anaya/ui`), `packages/ui/vite.config.ts`, `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/icons/Icon.test.tsx`

**Interfaces:**
- Produces: `iconNames` (sorted file basenames, `as const`), `type IconName`, `iconSizes = ['xs', 'sm', 'md', 'lg', 'xl'] as const`, `type IconSize`.
- Produces `Icon({ name, size, label }: { name: IconName; size?: IconSize; label?: string })`. It renders `<svg class="a-icon" data-size={size} aria-hidden="true" focusable="false"><use href={`${spriteUrl}#${name}`} /></svg>`, with `spriteUrl` from `import spriteUrl from './sprite.svg?url'`. With `label`: `role="img"` and `aria-label`, and no `aria-hidden`. Without `size`, there is no `data-size` and the size comes from `--icon-context-size`. `Icon.options = { size: iconSizes }`.
- `<use>` does not load `data:` URLs, so `vite.config.ts` sets `build.assetsInlineLimit` to `(file) => (file.endsWith('.svg') ? false : undefined)`. The app's Vite config needs the same line at step 4.
- Produces tokens: `--icon-size-xs` to `--icon-size-xl` (from `--icon-xs` to `--icon-xl`), `--icon-stroke-width: var(--icon-stroke)` and `--icon-context-size: var(--icon-size-md)` (Decision 14). `icon.css` sets `fill: none`, `stroke: currentColor`, `stroke-linecap: round`, `stroke-linejoin: round`, `flex: none` and the size slots.
- Produces `node scripts/build-icons.mjs [--check]`: writes `sprite.svg` (`<symbol id="<name>" viewBox="0 0 24 24">` per file) and `names.ts`, which starts with `// Generated by scripts/build-icons.mjs. Do not edit.` With `--check`, it builds in memory and exits 1, naming the stale file, when either file differs from disk.

- [ ] **Step 1: Split the round-1 sprite into one file per glyph**

Run this once from the repository root and do not commit it. It skips `anaya-mark`, the retired round-1 mark; the Peak `Logo` component comes in step 2.

```bash
node --input-type=module -e "
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
const src = readFileSync('docs/design/mockups/round-1/_shared/icons.svg', 'utf8');
const out = 'packages/ui/src/icons/svg';
mkdirSync(out, { recursive: true });
let n = 0;
for (const [, id, body] of src.matchAll(/<symbol id=\"i-([a-z0-9-]+)\" viewBox=\"0 0 24 24\">([\s\S]*?)<\/symbol>/g)) {
  writeFileSync(out + '/' + id + '.svg', '<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">' + body + '</svg>\n');
  n++;
}
console.log(n);"
```

Expected output: `38`.

- [ ] **Step 2: Write the failing tests**

`Icon.test.tsx`:
- `iconNames` has 38 entries, includes `missions` and `chevron-right`, and equals the sorted basenames from `import.meta.glob('./svg/*.svg')`.
- `<Icon name="inbox" />` renders `svg.a-icon` with `aria-hidden="true"`, a `use` whose `href` ends in `#inbox`, a computed width of 16px and a stroke-width of `1.75px`. `size="xl"` gives 24px.
- `<Icon name="inbox" label="Inbox" />` has role `img` and accessible name `Inbox`.
- The sprite's symbol ids equal `iconNames`, and the sprite holds as many `stroke="none"` attributes as the source files (Decision 5).
- `fetch(spriteUrl)` succeeds and its text contains `<symbol id="inbox"`.

`test/types.check.tsx`, which `npm run typecheck` covers:

```tsx
// @ts-expect-error unknown icon names fail the type check (§5.10)
<Icon name="rocket" />;
// @ts-expect-error unknown sizes fail the type check
<Icon name="inbox" size="huge" />;
```

- [ ] **Step 3: Run them and watch them fail**

Run: `npm test -w @anaya/ui -- src/icons && npm run typecheck`
Expected: FAIL; the type check also fails until `names.ts` exists.

- [ ] **Step 4: Write `build-icons.mjs` and run it**

svgo options, checked with svgo 4.1.0:

```js
optimize(svg, { multipass: true, plugins: [{ name: 'preset-default',
  params: { overrides: { removeUselessStrokeAndFill: false, removeUnknownsAndDefaults: false } } }] });
```

Run: `npm run icons -w @anaya/ui`
Expected: `sprite.svg` and `names.ts` written, with 38 names.

- [ ] **Step 5: Write `Icon.tsx`, both `icon.css` files, `Icon.gallery.tsx` and the exports**

The gallery renders each size with `missions`; an extra named `All glyphs` renders every name with the name as a caption.

- [ ] **Step 6: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint && npm run icons:check`
Expected: all pass; `icons:check` exits 0.

- [ ] **Step 7: Commit**

```bash
git add packages/ui package.json
git commit -m "feat(ui): add Icon and the sprite build"
```

### Task 8: Text

Read first: §5.5 (text colors), §5.6, §7.1 (`Text`).

**Files:**
- Create: `packages/ui/src/tones.ts`, `packages/ui/src/components/Text/Text.tsx`, `text.css`, `Text.gallery.tsx`; `packages/ui/src/tokens/components/text.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`, `packages/ui/test/types.check.tsx`
- Test: `packages/ui/src/components/Text/Text.test.tsx`

**Interfaces:**
- Produces in `src/tones.ts`: `tones = ['neutral', 'info', 'success', 'warning', 'critical'] as const` and `type Tone`.
- Produces `textVariants` (the 11 styles of §5.6, in table order) and `type TextVariant`; `textColors = ['primary', 'secondary', 'tertiary', 'link', ...tones] as const` and `type TextColor`.
- Produces `Text({ variant = 'body', color, numeric, truncate, as = 'span', id, children })`, with `as: 'span' | 'p' | 'div' | 'h1' | 'h2' | 'h3' | 'h4' | 'label' | 'time'`. It renders `<as class="a-text" data-variant data-color? data-numeric? data-truncate?>`. With no `color`, the text inherits its color. `Text.options = { variant: textVariants, color: textColors }`.
- Produces tokens: `--text-<variant>-font: var(--type-<variant>)` and `--text-<variant>-tracking: var(--type-<variant>-tracking)` for all 11 variants. Colors read the system `--text-*` and `--tone-*-ink` tokens directly.

- [ ] **Step 1: Write the failing test**

- Table-driven against the §5.6 regular column: each variant's computed font size and weight at 1280 (large-title 30px/700, title-1 24px/700, title-2 17px/700, title-3 15px/600, headline 13px/600, body 13px/400, callout 12.5px/500, subheadline 12px/400, footnote 11.5px/400, caption 11px/600, caption-2 10px/600), and `body` at 390 is 17px with a 22px line.
- `color="secondary"` resolves to the same color as `var(--text-secondary)`, and `color="critical"` to `var(--tone-critical-ink)`. With no `color`, the text matches its parent's color.
- `numeric` gives `font-variant-numeric: tabular-nums`. `truncate` gives `overflow: hidden`, `text-overflow: ellipsis` and `white-space: nowrap`.
- `as="h2"` renders an `h2`. axe passes.
- In `types.check.tsx`, `@ts-expect-error` on `<Text variant="huge">` and `<Text color="blue">`.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Text`
Expected: FAIL.

- [ ] **Step 3: Write `tones.ts`, `Text.tsx`, both `text.css` files, the gallery entry and the exports**

The gallery renders each combination with the sentence `Three decisions are waiting for you`.

- [ ] **Step 4: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Text"
```

### Task 9: Surface

Read first: §5.2, §5.3, §5.4, §5.8, §7.1 (`Surface`), Decisions 6, 7 and 10.

**Files:**
- Create: `packages/ui/src/components/Surface/Surface.tsx`, `surface-root.ts`, `surface.css`, `Surface.gallery.tsx`; `packages/ui/src/tokens/components/surface.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Surface/Surface.test.tsx`

**Interfaces:**
- Produces `materials = ['clear', 'regular', 'thick', 'inset', 'solid'] as const` and `type Material`.
- Produces `Surface({ material = 'regular', as = 'div', children })`, with `as: 'div' | 'section' | 'article'`, which renders `<as class="a-surface" data-material>`; `Surface.options = { material: materials }`.
- Produces, internal and not exported from `index.ts`: `surfaceRoot(material: Material, ownClass: string): { className: string; 'data-material': Material }`, returning `className` `a-surface <ownClass>`. Card and Button use it.
- Produces tokens: `--surface-radius: var(--radius-card)`, `--surface-nest-inset: 0px` (Decision 7), `--surface-rim: var(--rim-gradient)`, `--surface-rim-mask: var(--rim-mask)`, `--surface-rim-width: 1px`, `--surface-forced-outline: var(--forced-outline)`, and for each material `--surface-<m>-bg`, `--surface-<m>-filter` and `--surface-<m>-shadow`:

| Material | bg | filter | shadow |
|---|---|---|---|
| clear | `--material-clear` | `--material-filter` | `--shadow-float` |
| regular | `--material-regular` | `--material-filter` | `--shadow-glass` |
| thick | `--material-thick` | `--material-filter-thick` | `--shadow-sheet` |
| inset | `--material-inset` | `none` | `none` |
| solid | `--material-regular-solid` | `none` | `--shadow-glass` |

- Produces the CSS contract from Decisions 6 and 7: `:where(.a-surface)` sets `position: relative`, `border-radius: var(--surface-radius)`, `--nest-radius: var(--surface-radius)` and `--nest-inset: var(--surface-nest-inset)`; `.a-surface` sets `--radius-inset`; each `.a-surface[data-material="<m>"]` block declares `background-color`, `backdrop-filter` and `box-shadow` directly. Every material except inset gets a `::before` rim: `position: absolute`, `inset: 0`, `padding: var(--surface-rim-width)`, `border-radius: inherit`, `background: var(--surface-rim)`, `mask: var(--surface-rim-mask)`, `mask-composite: exclude`, `pointer-events: none`. Under `@media (forced-colors: active)`, Surface gets `outline: var(--surface-forced-outline)`.

- [ ] **Step 1: Write the failing test**

- For each material, computed `background-color`, `backdrop-filter` and `box-shadow` equal the resolved tokens in the table. The `::before` of clear, regular, thick and solid has `mask-composite: exclude`; inset has no `::before` content.
- With `reduceTransparency: true`, a regular Surface has the solid background and `backdrop-filter: none`.
- A probe child with `border-radius: var(--radius-inset)` inside a standalone Surface computes to 22px (Task 11 tests the nested case).
- Composition contract: an element with `class="a-surface a-test"` and `data-material="regular"`, under a `style[data-test]` rule `@layer components { .a-test { background-color: var(--fill-primary); } }`, still computes the regular material's background.
- Review Focus 5: under `emulateMedia({ 'forced-colors': 'active' })`, a Surface's `outline-style` is `solid`.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Surface`
Expected: FAIL.

- [ ] **Step 3: Write `Surface.tsx`, `surface-root.ts`, both `surface.css` files, the gallery entry (`onBackdrop: true`) and the exports**

- [ ] **Step 4: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Surface"
```

### Task 10: Button

Read first: §5.5 (accent rules), §5.8, §5.9, §6.2 (the worked example is the pattern to follow), §7.2 (`Button`), §10, Decisions 13 and 14.

**Files:**
- Create: `packages/ui/src/components/Button/Button.tsx`, `button.css`, `Button.gallery.tsx`; `packages/ui/src/tokens/components/button.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`, `packages/ui/test/types.check.tsx`
- Test: `packages/ui/src/components/Button/Button.test.tsx`

**Interfaces:**
- Consumes: `Icon` and `IconName` (Task 7), `surfaceRoot` (Task 9).
- Produces `buttonOptions = { variant: ['primary', 'tinted', 'secondary', 'plain', 'glass'], size: ['sm', 'md', 'lg'], tone: ['accent', 'critical'] } as const`; `type ButtonVariant`, `ButtonSize` and `ButtonTone` derived from it; `Button.options = buttonOptions`.
- Produces `ButtonProps = Omit<AriaButtonProps, 'className' | 'style' | 'children'> & { variant?: ButtonVariant; size?: ButtonSize; tone?: ButtonTone } & ({ children: ReactNode; icon?: IconName; label?: undefined } | { children?: undefined; icon: IconName; label: string })`. The icon-only form requires `label` through the type.
- Produces `Button(props: ButtonProps)`: a React Aria `Button` with `className="a-button"` (`surfaceRoot('clear', 'a-button')` for `glass`), `data-variant`, `data-size` and `data-tone`, plus `data-icon-only` and `aria-label={label}` in the icon-only form. Children: an `Icon` without `size` (it takes `--icon-context-size`), then `<span class="a-button-label">` holding `children`. Defaults: secondary, md, accent.
- Produces tokens: the §6.2 set, extended:
  - Every button: `--button-radius`, `--button-height-sm|md|lg` (from `--control-height-*`), `--button-padding-inline-sm|md|lg` (`--ref-space-10`, `-12`, `-16`), `--button-gap: var(--gap-xs)`, `--button-font: var(--type-callout)`, `--button-tracking: var(--type-callout-tracking)`, `--button-icon-size: var(--icon-sm)`, `--button-hover-layer: var(--hover-layer)`, `--button-disabled-opacity: 0.4`, `--button-hit-inset-sm|md|lg: min(0px, calc((var(--button-height-<s>) - var(--hit-min)) / 2))`, `--button-forced-outline: var(--forced-outline)`.
  - Per variant, following §6.2: all five get `--button-<v>-radius` (each `var(--button-radius)`) and `--button-<v>-fg`. Primary and secondary also get `-bg` and `-shadow`, with the §6.2 values. Tinted gets `-bg` and writes `--_shadow: none` in the stylesheet, as §6.2 does. Plain gets `--button-plain-bg: transparent` and `--button-plain-fg: var(--accent-ink)`, and writes `--_shadow: none`. Glass gets only radius and `--button-glass-fg: var(--text-primary)`, because Surface clear paints it; a glass background or shadow token would never reach the screen, so the propagation test would fail on it.
  - Critical tone: `--button-critical-primary-bg: var(--tone-critical-solid)`, `--button-critical-primary-fg: var(--text-on-solid)`, `--button-critical-primary-shadow: var(--shadow-solid-critical)`, `--button-critical-tinted-bg: var(--tone-critical-tint)`, `--button-critical-tinted-fg: var(--tone-critical-ink)`, and `--button-critical-fg: var(--tone-critical-ink)` for the labels of secondary, plain and glass buttons.
- Produces the CSS shape: slots `--_radius`, `--_bg`, `--_fg`, `--_shadow`, `--_height`, `--_padding`, `--_hit` and `--_layer` (default `none`). The base rule reads only slots: it paints `background-color: var(--_bg)` and `background-image: var(--_layer)`, sizes with `min-block-size: var(--_height)` (never a fixed height, so text spacing overrides cannot clip the label; §10), and sets `--icon-context-size: var(--button-icon-size)`. Then:
  - `::after` extends the hit area with `inset: var(--_hit)`.
  - `[data-icon-only]` sets `inline-size: var(--_height)` and `padding-inline: 0`.
  - The label never wraps (`white-space: nowrap`); `.a-button-label` truncates with an ellipsis, and the button has `max-inline-size: 100%`.
  - States: `[data-hovered]` sets `--_layer: var(--button-hover-layer)`; `[data-pressed]` sets `scale: var(--press-scale)`; `[data-focus-visible]` sets the focus ring; `[data-disabled]` sets `opacity: var(--button-disabled-opacity)`.
  - Under `@media (forced-colors: active)`, the outline is `var(--button-forced-outline)`.

- [ ] **Step 1: Write the failing test**

- Defaults: a `button.a-button` with `data-variant="secondary"`, `data-size="md"` and `data-tone="accent"`.
- Paint table: for every variant and tone, computed `background-color`, `color` and `box-shadow` equal the resolved tokens. Primary/accent is `rgb(0, 111, 243)` (`--solid-blue`) on white. Glass computes `--material-clear` and `--material-filter`, because Surface wins.
- Shape: border-radius 9999px; md is 28px tall at 1280 and 36px at 390.
- Icon-only: `aria-label` set, `inline-size` equal to `block-size`, and the icon 15px wide (`--button-icon-size`). In `types.check.tsx`, `@ts-expect-error` on `<Button icon="plus" />` (no label), on `<Button variant="danger">Delete</Button>`, and on `<Button className="x">Go</Button>`.
- Keyboard: Tab sets `data-focus-visible` and a `3px solid` outline in the accent ink; Enter and Space each call `onPress` once.
- Press: while Space is held (`userEvent.keyboard('{Space>}')`), `data-pressed` is set and `scale` reaches `0.97` (`expect.poll`); releasing it (`userEvent.keyboard('{/Space}')`) calls `onPress` once.
- Disabled: `isDisabled` sets `data-disabled` and opacity 0.4, and `onPress` is not called.
- Review Focus 1: with `textSize: 'largest'`, an md button is 35px tall and its label's box fits inside the button's box.
- Review Focus 2: with `textSize: 'smaller'`, an sm button is 22.5px tall, and its `::after` top inset is -0.75px, so the hit area is 24px. At 390 wide, an sm button is 32px tall with a -6px inset, so the hit area is 44px.
- Review Focus 3: a button with a 120-character unbroken label inside a 240px-wide parent is at most 240px wide, and its label's `text-overflow` is `ellipsis`.
- Review Focus 4: inside `dir="rtl"`, a button's icon box sits right of its label box.
- Review Focus 5: under `forced-colors: active`, `outline-style` is `solid`.
- axe passes for every combination and for the icon-only form.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Button`
Expected: FAIL.

- [ ] **Step 3: Write `Button.tsx`, both `button.css` files, the gallery entry and the exports**

The entry sets `onBackdrop: true`, because the glass variant must not sit on a glass card (§5.2). Each combination renders `Approve and start` with no icon. Extras: icon-only (`icon="plus"`, `label="New task"`) in each variant; with an icon (`icon="check"`); disabled; and a long label.

- [ ] **Step 4: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Button"
```

### Task 11: Card and CardHeader

Read first: §5.2 (glass never on glass), §5.4 (concentric rule), §5.6 (card heads), §7.5 (`Card`, `CardHeader`), Decisions 6 and 7.

**Files:**
- Create: `packages/ui/src/components/Card/Card.tsx`, `CardHeader.tsx`, `card.css`, `Card.gallery.tsx`; `packages/ui/src/tokens/components/card.css`
- Modify: `packages/ui/src/anaya-ui.css`, `packages/ui/src/index.ts`
- Test: `packages/ui/src/components/Card/Card.test.tsx`

**Interfaces:**
- Consumes: `surfaceRoot` (Task 9), `Button` and `Text` in the gallery entry.
- Produces `Card({ as = 'section', children }: { as?: 'section' | 'article' | 'div'; children: ReactNode })`. It renders `surfaceRoot('regular', 'a-card')` on its root and provides a title id (`useId`) through context. When a direct child is a `CardHeader` element, it sets `aria-labelledby` to that id. `Card.options = {}`.
- Produces `CardHeader({ title, subtitle, actions, level = 2 }: { title: ReactNode; subtitle?: ReactNode; actions?: ReactNode; level?: 2 | 3 | 4 })`, which renders `div.a-card-header` > (`div.a-card-header-text` > `h<level>.a-card-header-title#<id>` + `p.a-card-header-subtitle`) + `div.a-card-header-actions`. It has no options.
- Produces tokens: `--card-radius: var(--radius-card)`, `--card-padding: var(--ref-space-14)`, `--card-gap: var(--ref-space-12)`, `--card-header-gap: var(--gap-sm)`, `--card-title-font` and `--card-title-tracking` (headline by default; title-3 inside a nested `@media (--compact-metrics)` block, per §5.6 "card heads on phone"), `--card-title-color: var(--text-primary)`, `--card-subtitle-font`, `--card-subtitle-tracking` (subheadline) and `--card-subtitle-color: var(--text-secondary)`.
- Produces the CSS shape: `.a-card` sets `--nest-radius: var(--card-radius)`, `--nest-inset: var(--card-padding)`, its radius, padding and a column flex with `--card-gap`, and `min-inline-size: 0`. Title and subtitle use `overflow-wrap: anywhere`.

- [ ] **Step 1: Write the failing test**

- Root: a `section` with classes `a-surface` and `a-card`, `data-material="regular"`, the regular material's background, border-radius 22px at 1280 and 26px at 390, and 14px padding.
- Concentric rule: a probe child with `border-radius: var(--radius-inset)` computes to 8px at 1280 and 12px at 390.
- With a `CardHeader` titled `Needs you`, `getByRole('region', { name: 'Needs you' })` finds the card. Without a header there is no `aria-labelledby`.
- The title is 13px and weight 600 at 1280, and 17px at 390.
- Review Focus 1: with `textSize: 'largest'` and a 40-character title in a 320px card, the title wraps (its height exceeds one line) and `card.scrollWidth <= card.clientWidth`.
- Review Focus 3: with a 120-character unbroken title in a 320px card, `card.scrollWidth <= card.clientWidth`.
- Review Focus 4: inside `dir="rtl"`, the actions' box sits left of the heading's box.
- axe passes.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- src/components/Card`
Expected: FAIL.

- [ ] **Step 3: Write `Card.tsx`, `CardHeader.tsx`, both `card.css` files, the gallery entry (`onBackdrop: true`) and the exports**

The default combination renders `CardHeader` with title `Needs you`, subtitle `3 decisions are waiting`, a plain `Show all` button as the action, and one `Text` line of fictional body copy. Extras: a card without a header, and a card with a long title.

- [ ] **Step 4: Run the tests and the gates**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add packages/ui
git commit -m "feat(ui): add Card and CardHeader"
```

### Task 12: Gallery app, coverage and axe

Read first: §6.6 (item 7), §6.7, §6.8, §9.2 (document title), §11 (gallery coverage and accessibility rows).

**Files:**
- Create: `packages/ui/gallery/main.tsx`, `App.tsx`, `ComponentPage.tsx`, `entries.ts`, `url.ts`
- Modify: `packages/ui/gallery/index.html` (`lang="en"`, `viewport-fit=cover`, the `color-scheme` meta with `light dark`, title `Gallery · Anaya`), `packages/ui/test/setup.ts` (restore the starting URL after each test, because App writes the URL)
- Test: `packages/ui/test/gallery.test.tsx`

**Interfaces:**
- Consumes: the gallery kit (Task 1), `applySettings` and `UiSettings` (Task 4), every component.
- Produces `entries: GalleryEntry[]` in `entries.ts`, the flattened default exports of `import.meta.glob('../src/**/*.gallery.tsx', { eager: true, import: 'default' })`.
- Produces in `url.ts`:
  - `interface GalleryState extends UiSettings { component: string; frame: 'regular' | 'compact'; embed: boolean }`
  - `readState(search: string): GalleryState` and `writeState(state: GalleryState): string`. The query keys are `component`, `appearance`, `accent`, `text`, `transparency`, `contrast`, `motion`, `frame` and `embed`; defaults are left out of the query.
- Produces `ComponentPage({ entry }: { entry: GalleryEntry })`. It renders the entry name as an `h2`, then one cell per combination, then the extras under `h3` labels. Each cell is `<div data-gallery-combo={comboKey(combo)}>` holding the render, a caption with the key (or `default`), and `<details><summary>HTML</summary><pre><code>` with the render's `innerHTML`, captured in `useLayoutEffect`. Cells sit in one `Card` around a `Grid`, unless `onBackdrop` is set, in which case the `Grid` sits on the backdrop. One card per page keeps the blur budget of §5.3.
- Produces `App`, built only from `@anaya/ui` components, `@anaya/ui/gallery` and plain elements, with no `className` or `style` (the Task 2 gate enforces this):
  - a `Page` with the title `Gallery` (`Text`, large-title, `h1`)
  - a settings bar: groups of small `Button`s with `aria-pressed`, `tinted` when active and `plain` when not, for appearance, accent, text size, reduce transparency, increase contrast, reduce motion, and size (regular or compact)
  - a row of component buttons
  - the `ComponentPage`, or in compact a 390 by 844 `<iframe title="Compact preview">` whose `src` is the same state with `frame=regular&embed=1`
  - Every change writes the URL with `history.replaceState` and calls `applySettings`. With `embed`, only the `ComponentPage` renders.

- [ ] **Step 1: Write the failing test**

`test/gallery.test.tsx`:

```tsx
import * as ui from '../src/index';
import { entries } from '../gallery/entries';

test('every component with options has exactly one gallery entry, using the same options object', () => {
  const withOptions = Object.entries(ui).filter(([, v]) => typeof v === 'function' && 'options' in v);
  expect(entries.map((e) => e.name).sort()).toEqual(withOptions.map(([k]) => k).sort());
  for (const e of entries) expect(e.options).toBe((ui as Record<string, { options?: unknown }>)[e.name]?.options);
});

test.each(entries.map((e) => [e.name, e] as const))('%s renders every combination', async (_name, entry) => {
  await render(<ComponentPage entry={entry} />);
  for (const combo of combinations(entry.options)) {
    const cell = document.querySelector(`[data-gallery-combo="${comboKey(combo)}"]`);
    expect(cell?.querySelector(`.a-${kebab(entry.name)}`), comboKey(combo)).not.toBeNull();
  }
});
```

Also:
- For each entry, in light and in dark (`applySettings`), `expectNoAxeViolations` passes on the rendered page. If axe reports `color-contrast` on `color="tertiary"` cells, exclude those cells from that one rule with a comment citing §5.5 (tertiary is for disabled text and decorative glyphs only). Any other violation is a bug to fix.
- `readState(writeState(s))` round-trips a non-default state.
- Rendering `App` and pressing the `Dark` button sets the meta content to `dark` and puts `appearance=dark` in `location.search`.
- With `frame=compact`, App renders an iframe 390 wide.

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/gallery.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Write the gallery files**

- [ ] **Step 4: Run the tests and the gates, then look at the gallery**

Run: `npm test -w @anaya/ui && npm run typecheck && npm run lint && npm run build -w @anaya/ui`
Expected: all pass; the build writes `packages/ui/dist/gallery`.

Run: `npm run gallery`, open the printed URL, and step through every component in light, dark, each accent, reduce transparency, increase contrast and compact. Expected: no console errors; glass reads as in round 1; compact shows the iOS sizes.

- [ ] **Step 5: Commit**

```bash
git add packages/ui/gallery packages/ui/test/gallery.test.tsx
git commit -m "feat(ui): add the gallery app with coverage and axe checks"
```

### Task 13: Token propagation test and the exit check

Read first: §6.2, §11 (token propagation row), §14 (step 1 exit check).

**Files:**
- Create: `packages/ui/test/propagation.cases.ts`
- Test: `packages/ui/test/propagation.test.tsx`

**Interfaces:**
- Consumes: `entries` and `ComponentPage` (Task 12), every token file.
- Produces in `propagation.cases.ts`:

```ts
export interface PropagationCase {
  token: `--${string}`;
  sentinel: string;                  // '7px', 'rgb(1, 2, 3)', '0 0 0 7px rgb(1, 2, 3)', 'italic 600 21px/1 serif'
  component: string;                 // the gallery entry to render
  select: string;                    // every match must show the sentinel
  read: (el: Element) => string;     // the computed value under test
  expected: string;
  unchanged?: string;                // matches must keep the value they had before the sentinel
  setup?: () => Promise<void>;       // viewport, hover and the like
}
export const cases: PropagationCase[];
export const notTested: Record<`--${string}`, string>; // token, then the reason; expected to stay empty
```

- [ ] **Step 1: Write the failing test**

`propagation.test.tsx`:
- **Completeness:** every custom property declared in `src/tokens/components/*.css` (via `import.meta.glob(..., { query: '?raw', import: 'default', eager: true })` and `tokenNames`) appears in `cases` or in `notTested`. A new component token without a case fails here.
- **Each case:** render `<ComponentPage entry={...} />`, run `setup`, record the `read` value of every `unchanged` match, inject `<style data-test>@layer themes { :root { <token>: <sentinel>; } }</style>`, then assert that `select` matches at least one element, that every match reads `expected`, and that every `unchanged` match kept its recorded value.
- **Required rows** (write the rest so the completeness check passes):

| Token | Sentinel | Component | Must change | Must not change |
|---|---|---|---|---|
| `--button-primary-radius` | `7px` | Button | `.a-button[data-variant="primary"]` (border-top-left-radius) | `.a-button:not([data-variant="primary"])` |
| `--button-radius` | `7px` | Button | `.a-button` | none |
| `--radius-control` | `7px` | Button | `.a-button` | none |
| `--accent-solid` | `rgb(1, 2, 3)` | Button | `[data-variant="primary"][data-tone="accent"]` (background-color) | `[data-tone="critical"]` |
| `--accent-ink` | `rgb(1, 2, 3)` | Button | `[data-variant="tinted"][data-tone="accent"]`, `[data-variant="plain"][data-tone="accent"]` (color) | none |
| `--button-height-md` | `41px` | Button | `[data-size="md"]` (block-size) | `[data-size="sm"]`, `[data-size="lg"]` |
| `--type-body` | `italic 400 21px/1 serif` | Text | `[data-variant="body"]` (font-size `21px`) | `[data-variant="headline"]` |
| `--card-radius` | `7px` | Card | `.a-card` | none |
| `--material-regular` | `rgb(1, 2, 3)` | Card | `.a-card` (background-color) | none |

- [ ] **Step 2: Run it and watch it fail**

Run: `npm test -w @anaya/ui -- test/propagation.test.tsx`
Expected: FAIL in the completeness check, which lists every component token that has no case yet.

- [ ] **Step 3: Write the remaining cases** until the completeness check is empty. A case that fails for a reason other than a missing case is a real bypass: fix the component so it reads its token. Do not change the case.

- [ ] **Step 4: Run the whole suite and the gates**

Run: `npm run lint && npm run typecheck && npm test && npm run icons:check`
Expected: everything passes.

- [ ] **Step 5: The exit check, by eye**

Change one line in `packages/ui/src/tokens/components/button.css` to `--button-primary-radius: var(--ref-radius-6);`. With `npm run gallery` running, capture the Button page before and after with `npx playwright screenshot --full-page --viewport-size="1280,900" --wait-for-selector="[data-gallery-combo]" "<gallery URL>/?component=Button" <scratch path>.png`. Expected: every primary button has 6px corners, and every other button is still a capsule. Revert the line, check `git diff` is empty, and keep the two screenshots for the owner (outside the repository).

- [ ] **Step 6: Commit**

```bash
git add packages/ui/test/propagation.cases.ts packages/ui/test/propagation.test.tsx
git commit -m "test(ui): add the token propagation test"
```

### Task 14: CI and docs

Read first: §11 (opening line), `CLAUDE.md`, `README.md`.

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `CLAUDE.md`, `README.md`

**Interfaces:**
- Consumes: the root scripts `icons:check`, `lint`, `typecheck` and `test`, and the package script `build`.

- [ ] **Step 1: Write the workflow**

```yaml
name: CI
on:
  push:
    branches: [main]
  pull_request:
permissions:
  contents: read
concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: actions/setup-node@v7
        with:
          node-version-file: .nvmrc
          cache: npm
      - run: npm ci
      - run: npx playwright install --with-deps chromium
      - run: npm run icons:check
      - run: npm run lint
      - run: npm run typecheck
      - run: npm test
      - run: npm run build -w @anaya/ui
```

- [ ] **Step 2: Check the workflow locally**

Run: `npm ci && npm run icons:check && npm run lint && npm run typecheck && npm test && npm run build -w @anaya/ui`
Expected: every command exits 0, which is what the job runs. The first run on GitHub happens when the owner pushes.

- [ ] **Step 3: Commit the workflow**

```bash
git add .github/workflows/ci.yml
git commit -m "ci: run the design system gates on GitHub Actions"
```

- [ ] **Step 4: Update the docs**

In `CLAUDE.md`, replace "There is no application code, so there are no build, lint or test commands yet." with the package's state, and add a commands section listing `npm install`, `npx playwright install chromium`, `npm run gallery`, `npm test`, `npm run lint`, `npm run typecheck`, `npm run icons` and `npm run icons:check`, one line each. In `README.md`, tick "Design system package: tokens, core components and a component gallery", add `packages/ui/` to the repository layout, and say the gallery runs with `npm run gallery` while there is still no app to install. Use plain sentences and no em dashes.

```bash
git add CLAUDE.md README.md
git commit -m "docs: add the design system commands"
```
