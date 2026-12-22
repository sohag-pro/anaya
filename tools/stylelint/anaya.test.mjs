import { test } from 'node:test';
import assert from 'node:assert/strict';
import stylelint from 'stylelint';
import config from '../../stylelint.config.mjs';

const COMPONENT = 'packages/ui/src/components/X/x.css';
const COMPONENT_TOKENS = 'packages/ui/src/tokens/components/x.css';
const SYSTEM = 'packages/ui/src/tokens/system.css';
const wrap = (body) => body;
const tokens = (body) => `:root { ${body} }`;

// Each row: [file, code, expected rule or null for "no warnings"]
const rows = [
  ['packages/ui/src/anaya-ui.css', '.a-x { color: currentColor; }', 'anaya/layered'],
  ['packages/ui/src/anaya-ui.css', '@media (width > 1px) { .a-x {} }', 'anaya/layered'],
  ['packages/ui/src/tokens/media.css', '@custom-media --compact (width < 700px);', null],
  [COMPONENT, '@layer components { .a-x { color: currentColor; } }', 'anaya/layered'],
  [COMPONENT, '@layer { .a-x { color: currentColor; } }', 'anaya/layered'],
  [COMPONENT_TOKENS, '@layer tokens { :root { --x-radius: 0; } }', 'anaya/layered'],
  [COMPONENT, wrap('.a-x { color: #fff; }'), 'color-no-hex'],
  [COMPONENT, wrap('.a-x { color: red; }'), 'color-named'],
  [COMPONENT, wrap('.a-x { background: linear-gradient(red, blue); }'), 'function-disallowed-list'],
  [COMPONENT, wrap('.a-x { margin-inline: 4px; }'), 'unit-disallowed-list'],
  [COMPONENT, wrap('.a-x { scale: .97; }'), 'anaya/no-bare-numbers'],
  [COMPONENT, wrap('.a-x { flex: 1; opacity: 0; inline-size: 100%; color: transparent; }'), null],
  [COMPONENT, wrap('.a-x { padding: var(--ref-space-4); }'), 'anaya/no-ref-tokens'],
  [COMPONENT, wrap('.a-x { margin-left: 0; }'), 'logical-css/require-logical-properties'],
  [COMPONENT, wrap('.a-x { color: currentColor !important; }'), 'declaration-no-important'],
  [COMPONENT, wrap('#x {}'), 'selector-max-id'],
  [COMPONENT, wrap('.x {}'), 'selector-class-pattern'],
  [COMPONENT, wrap('.a-x { color: var(--nope); }'), 'csstools/value-no-unknown-custom-properties'],
  ['packages/ui/src/anaya-ui.css', '@import "./tokens/system.css";', 'anaya/layered'],
  ['packages/ui/src/anaya-ui.css', '@import "./tokens/system.css" layer(oops);', 'anaya/layered'],
  ['packages/ui/src/anaya-ui.css', '@layer reset, tokens, base, layout, components, themes, extras;', 'anaya/layered'],
  ['packages/ui/src/anaya-ui.css', '@layer reset, tokens, base, layout, components, themes;\n@import "./tokens/system.css" layer(tokens);', null],
  [COMPONENT, wrap('.a-x { grid-template-columns: 1fr 2fr; }'), null],
  [COMPONENT, wrap('.a-x { grid-template-columns: 1px 2zz; }'), 'unit-disallowed-list'],
  [COMPONENT, wrap('.a-x { grid-template-columns: 2zz; }'), 'unit-allowed-list'],
  [COMPONENT_TOKENS, tokens('--x-radius: var(--radius-crontrol);'), 'anaya/fallback-first-arg'],
  [COMPONENT_TOKENS, tokens('--x-radius: var(--x-radius-fallback, 1rem);'), 'anaya/fallback-first-arg'],
  [COMPONENT_TOKENS, tokens('--x-radius: var(--radius-card, 0);'), null],
  [COMPONENT_TOKENS, tokens('--x-radius: 6px;'), 'anaya/scale-literals'],
  // R1: --ref-space-12 is declared here so the row does not depend on Task 3 token files.
  [COMPONENT_TOKENS, tokens('--ref-space-12: 0.75rem; --x-width: 216px; --x-padding-inline: var(--ref-space-12);'), null],
  [COMPONENT_TOKENS, tokens('--x-bg: #fff;'), 'color-no-hex'],
  [SYSTEM, tokens('--gap-sm: 8px;'), 'anaya/scale-literals'],
  [SYSTEM, tokens('--type-body-tracking: -0.01em; --material-blur: 24px; --accent: #007AFF;'), null],
];

for (const [file, code, expected] of rows) {
  test(`${file} ${code.slice(0, 70)} -> ${expected ?? 'none'}`, async () => {
    const { results } = await stylelint.lint({ code, codeFilename: file, config });
    const rules = results[0].warnings.map((w) => w.rule);
    if (expected === null) {
      assert.deepEqual(results[0].warnings, []);
    } else {
      assert.ok(rules.includes(expected), `expected ${expected}, got ${JSON.stringify(results[0].warnings.map((w) => `${w.rule}: ${w.text}`))}`);
    }
  });
}
