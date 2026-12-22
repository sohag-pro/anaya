import { globSync } from 'node:fs';
import anaya from './tools/stylelint/anaya.mjs';

const COLOR_FUNCTIONS = ['rgb', 'rgba', 'hsl', 'hsla', 'hwb', 'lab', 'lch', 'oklab', 'oklch', 'color', 'color-mix', 'light-dark',
  'linear-gradient', 'radial-gradient', 'conic-gradient', 'repeating-linear-gradient', 'repeating-radial-gradient', 'repeating-conic-gradient'];
const NON_PERCENT_UNITS = ['px', 'rem', 'em', 'ex', 'ch', 'lh', 'rlh', 'vw', 'vh', 'vi', 'vb', 'vmin', 'vmax', 'dvh', 'svh', 'lvh', 'dvw',
  'svw', 'lvw', 'dvi', 'dvb', 'svi', 'svb', 'lvi', 'lvb', 'cqi', 'cqb', 'cqw', 'cqh', 'cqmin', 'cqmax', 'pt', 'pc', 'cm', 'mm', 'in', 'q',
  'ms', 's', 'deg', 'rad', 'turn', 'grad', 'dpi', 'dppx', 'x'];

// Component stylesheets: no literals at all (§6.1).
const STRICT = ['packages/ui/src/components/**/*.css', 'packages/ui/src/icons/*.css', 'packages/ui/src/styles/*.css'];

export default {
  plugins: [...anaya, 'stylelint-plugin-logical-css', 'stylelint-value-no-unknown-custom-properties'],
  ignoreFiles: ['**/node_modules/**', '**/dist/**', 'packages/ui/test/fixtures/**'],
  rules: {
    'anaya/no-ref-tokens': true,
    'declaration-no-important': true,
    'selector-max-id': 0,
    'selector-class-pattern': ['^a-[a-z0-9]+(-[a-z0-9]+)*$', { resolveNestedSelectors: true }],
    'logical-css/require-logical-properties': true,
    'logical-css/require-logical-keywords': true,
    'logical-css/require-logical-units': true,
    'csstools/value-no-unknown-custom-properties': [true, { importFrom: globSync('packages/ui/src/tokens/**/*.css') }],
  },
  overrides: [
    // Every imported stylesheet takes its layer from its @import in anaya-ui.css, so only the entry is checked (§6.4).
    { files: ['packages/ui/src/anaya-ui.css'], rules: { 'anaya/layered': true } },
    {
      files: STRICT,
      rules: {
        'color-no-hex': true,
        'color-named': 'never',
        'function-disallowed-list': [...COLOR_FUNCTIONS, 'url'],
        'unit-disallowed-list': NON_PERCENT_UNITS,
        'unit-allowed-list': ['%', 'fr'],
        'anaya/no-bare-numbers': true,
      },
    },
    {
      files: ['packages/ui/src/tokens/components/*.css'],
      rules: {
        'color-no-hex': true,
        'color-named': 'never',
        'function-disallowed-list': COLOR_FUNCTIONS,
        'anaya/scale-literals': ['-(radius|gap|font)$', '-(padding|margin|inset)(-|$)'],
        'anaya/fallback-first-arg': ['packages/ui/src/tokens/**/*.css'],
      },
    },
    {
      files: ['packages/ui/src/tokens/system.css', 'packages/ui/src/tokens/themes/*.css'],
      rules: { 'anaya/scale-literals': ['^--(space|gap|page-inset|radius|nest)-', '^--type-(?!.*-tracking$)'] },
    },
    { files: ['packages/ui/src/tokens/**/*.css'], rules: { 'anaya/no-ref-tokens': null } },
  ],
};
