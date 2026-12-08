import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { emulateTouch, parseColor, resolve } from './css';
import './fixtures/toolchain.css';

function probe(): HTMLDivElement {
  const el = document.createElement('div');
  el.className = 'a-probe';
  document.body.append(el);
  return el;
}

function addMeta(name: string, content: string): void {
  const meta = document.createElement('meta');
  meta.name = name;
  meta.content = content;
  document.head.append(meta);
}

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
