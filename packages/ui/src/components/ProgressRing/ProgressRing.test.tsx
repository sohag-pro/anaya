import { afterEach, expect, test, vi } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, emulateTouch, resolve } from '../../../test/css';
import { ProgressRing } from './ProgressRing';

function find(selector: string): Element {
  const el = document.querySelector(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const arc = () => getComputedStyle(find('.a-progress-ring-value'));
const color = (token: string) => resolve(`var(${token})`, 'color');
/** The painted and total lengths, in the units of the circle's `pathLength`. */
const dashes = () => arc().strokeDasharray.split(/[ ,]+/).map(Number.parseFloat);
const size = () => {
  const { width, height } = find('.a-progress-ring-svg').getBoundingClientRect();
  return [width, height];
};

afterEach(async () => {
  await emulateTouch(false);
  await emulateMedia({ 'forced-colors': 'none' });
});

test('the value paints its share of the circumference, with the caption in the centre', async () => {
  await render(<ProgressRing value={0.62} label="Weekly usage" caption="62%" />);
  const circumference = Number(find('.a-progress-ring-value').getAttribute('pathLength'));
  expect(dashes()[0]).toBeCloseTo(circumference * 0.62, 3);
  expect(dashes()[1]).toBe(circumference);
  const ring = find('.a-progress-ring').getBoundingClientRect();
  const caption = find('.a-progress-ring-caption');
  const box = caption.getBoundingClientRect();
  expect(caption.textContent).toBe('62%');
  expect(box.left + box.width / 2).toBeCloseTo(ring.left + ring.width / 2, 0);
  expect(box.top + box.height / 2).toBeCloseTo(ring.top + ring.height / 2, 0);
});

test('max scales the value and the share stays between nothing and a full ring', async () => {
  const view = await render(<ProgressRing value={3} max={12} label="Steps" />);
  expect(dashes()[0]).toBe(25);
  await view.rerender(<ProgressRing value={20} max={12} label="Steps" />);
  expect(dashes()[0]).toBe(100);
  expect(find('[role="meter"]').getAttribute('aria-valuenow')).toBe('12');
  // A zero-length dash with round caps would still paint a dot.
  await view.rerender(<ProgressRing value={0} max={12} label="Steps" />);
  expect(document.querySelector('.a-progress-ring-value')).toBeNull();
});

test('it is 64 pixels with a stroke of 7 that stays inside the box', async () => {
  await render(<ProgressRing value={0.5} label="Usage" />);
  expect(size()).toEqual([64, 64]);
  expect(arc().strokeWidth).toBe('7px');
  // A radius of 28.5 plus half the stroke ends exactly at the edge of the 64 by 64 viewBox.
  const drawn = find('.a-progress-ring-value') as SVGGraphicsElement;
  expect(drawn.getBBox().width).toBeCloseTo(57, 1);
  expect(arc().strokeLinecap).toBe('round');
});

test('at 390 it is 72 pixels', async () => {
  await page.viewport(390, 844);
  await render(<ProgressRing value={0.5} label="Usage" />);
  expect(size()).toEqual([72, 72]);
});

test('on a touch screen it is 72 pixels at any width', async () => {
  await emulateTouch(true);
  await render(<ProgressRing value={0.5} label="Usage" />);
  expect(size()).toEqual([72, 72]);
});

test('the value is in the accent over a grey track', async () => {
  await render(<ProgressRing value={0.62} label="Usage" />);
  expect(arc().stroke).toBe(color('--accent-solid'));
  expect(getComputedStyle(find('.a-progress-ring-track')).stroke).toBe(color('--fill-secondary'));
});

test('a tone paints its solid', async () => {
  await render(<ProgressRing value={0.9} tone="critical" label="Usage" />);
  expect(arc().stroke).toBe(color('--tone-critical-solid'));
});

test('a hue paints that hue', async () => {
  await render(<ProgressRing value={0.5} hue="teal" label="Usage" />);
  expect(arc().stroke).toBe(color('--hue-teal'));
});

test('when both are set the hue wins and dev warns', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  try {
    await render(<ProgressRing value={0.5} tone="critical" hue="teal" label="Usage" />);
    expect(arc().stroke).toBe(color('--hue-teal'));
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('hue takes precedence'));
  } finally {
    warn.mockRestore();
  }
});

test('it is a labelled meter with its value, and passes axe', async () => {
  const view = await render(<ProgressRing value={0.62} label="Weekly usage" caption="62%" />);
  const meter = find('[role="meter"]');
  expect(meter.getAttribute('aria-label')).toBe('Weekly usage');
  expect(meter.getAttribute('aria-valuenow')).toBe('0.62');
  expect(meter.getAttribute('aria-valuemin')).toBe('0');
  expect(meter.getAttribute('aria-valuemax')).toBe('1');
  expect(meter.getAttribute('aria-valuetext')).toBe('62%');
  await expectNoAxeViolations(view.container);
});

test('forced colors keep the value apart from the track', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<ProgressRing value={0.5} label="Usage" />);
  expect(arc().stroke).toBe(resolve('CanvasText'));
  expect(getComputedStyle(find('.a-progress-ring-track')).stroke).toBe(resolve('GrayText'));
});
