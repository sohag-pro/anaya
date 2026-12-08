import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { emulateTouch, resolve, setScheme, tokenNames } from './css';

const systemCss = (await import('../src/tokens/system.css?raw')).default;

test('every system token resolves', () => {
  const root = getComputedStyle(document.documentElement);
  for (const name of tokenNames(systemCss)) expect(root.getPropertyValue(name).trim(), name).not.toBe('');
});

test('every color token is a real color', () => {
  const colors = tokenNames(systemCss).filter((n) =>
    /^--(hue|ink|solid|tint|accent|tone|text|fill|chart)-|^--(accent|separator|hairline|field-border|selection-fill|hover-fill|shadow-color|scrim|backdrop-base)$|^--backdrop-\d$|^--material-(clear|regular|thick|inset)(-solid)?$|^--rim-(hi|mid|lo)$/.test(n));
  expect(colors.length).toBeGreaterThan(100);
  for (const name of colors) expect(resolve(`var(${name})`, 'background-color'), name).not.toBe('rgba(0, 0, 0, 0)');
});

function length(token: string): string {
  return resolve(`var(${token})`, 'block-size');
}
function type(token: string, read: 'font-size' | 'line-height'): string {
  return resolve(`var(${token})`, 'font', read);
}

type State = 'wide' | 'narrow' | 'touch';
const expected: [string, () => string, Record<State, string>][] = [
  ['--type-body size', () => type('--type-body', 'font-size'), { wide: '13px', narrow: '17px', touch: '17px' }],
  ['--type-body line', () => type('--type-body', 'line-height'), { wide: '17.5px', narrow: '22px', touch: '22px' }],
  ['--type-large-title size', () => type('--type-large-title', 'font-size'), { wide: '30px', narrow: '34px', touch: '34px' }],
  ['--type-large-title line', () => type('--type-large-title', 'line-height'), { wide: '36px', narrow: '41px', touch: '41px' }],
  ['--control-height-sm', () => length('--control-height-sm'), { wide: '24px', narrow: '32px', touch: '32px' }],
  ['--control-height-md', () => length('--control-height-md'), { wide: '28px', narrow: '36px', touch: '36px' }],
  ['--control-height-lg', () => length('--control-height-lg'), { wide: '32px', narrow: '44px', touch: '44px' }],
  ['--hit-min', () => length('--hit-min'), { wide: '24px', narrow: '44px', touch: '44px' }],
  ['--radius-card', () => length('--radius-card'), { wide: '22px', narrow: '26px', touch: '22px' }],
  ['--page-inset-inline', () => length('--page-inset-inline'), { wide: '24px', narrow: '16px', touch: '24px' }],
  ['--page-inset-end', () => length('--page-inset-end'), { wide: '32px', narrow: '120px', touch: '32px' }],
  ['--gap-grid', () => length('--gap-grid'), { wide: '12px', narrow: '10px', touch: '12px' }],
  ['--content-max', () => resolve('var(--content-max)', 'max-inline-size'), { wide: '1280px', narrow: 'none', touch: '1280px' }],
];

test.each<State>(['wide', 'narrow', 'touch'])('size-class values at %s', async (state) => {
  if (state === 'narrow') await page.viewport(390, 844);
  if (state === 'touch') await emulateTouch(true);
  for (const [name, read, values] of expected) expect(read(), `${name} (${state})`).toBe(values[state]);
});

test('colors pinned by the spec', () => {
  expect(resolve('var(--text-primary)')).toBe('rgb(0, 0, 0)');
  expect(resolve('var(--material-regular)', 'background-color')).toBe('rgba(255, 255, 255, 0.62)');
  expect(resolve('var(--field-border)')).toBe('rgb(132, 132, 136)');
  setScheme('dark');
  expect(resolve('var(--text-primary)')).toBe('rgb(255, 255, 255)');
});

test('rem tokens follow the text size, the hit area does not', () => {
  document.documentElement.style.fontSize = '125%';
  expect(type('--type-body', 'font-size')).toBe('16.25px');
  expect(length('--control-height-md')).toBe('35px');
  expect(length('--hit-min')).toBe('24px');
});

test('Inter is self-hosted', async () => {
  await document.fonts.load('13px "Inter Variable"');
  expect([...document.fonts].some((face) => face.family.replaceAll('"', '') === 'Inter Variable')).toBe(true);
  expect(document.fonts.check('13px "Inter Variable"')).toBe(true);
});
