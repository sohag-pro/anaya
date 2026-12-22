import { afterEach, expect, test, vi } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Meter } from './Meter';

const segments = () => [...document.querySelectorAll<HTMLElement>('.a-meter-segment')];
const fill = (el: HTMLElement) => getComputedStyle(el).backgroundColor;
const color = (value: string) => resolve(value, 'background-color');

const budget = [
  { label: 'Food', value: 0.4 },
  { label: 'Transport', value: 0.3, hue: 'teal' as const },
  { label: 'Bills', value: 0.2, tone: 'critical' as const },
  { label: 'Other', value: 0.1, hue: 'gray' as const },
];

afterEach(async () => {
  await emulateMedia({ 'forced-colors': 'none' });
});

test('four segments paint four strips in proportion, 2 px apart', async () => {
  await render(<Meter segments={budget} label="Budget" />);
  const bar = document.querySelector('.a-meter')!.getBoundingClientRect();
  const rects = segments().map((el) => el.getBoundingClientRect());
  expect(bar.height).toBe(8);
  expect(rects).toHaveLength(4);
  expect(rects[0]!.left).toBe(bar.left);
  expect(rects[3]!.right).toBeCloseTo(bar.right, 1);
  for (let i = 1; i < rects.length; i++) expect(rects[i]!.left - rects[i - 1]!.right).toBeCloseTo(2, 1);
  const painted = bar.width - 3 * 2;
  rects.forEach((rect, i) => expect(rect.width).toBeCloseTo(painted * budget[i]!.value, 0));
});

test('each segment paints its hue or tone, and the accent without one', async () => {
  await render(<Meter segments={budget} label="Budget" />);
  expect(segments().map(fill)).toEqual(
    ['var(--accent-solid)', 'var(--hue-teal)', 'var(--tone-critical-solid)', 'var(--hue-gray)'].map(color),
  );
});

test('it is a labelled meter that reads each share, and passes axe', async () => {
  const view = await render(<Meter segments={budget} label="Budget" />);
  const meter = document.querySelector('[role="meter"]')!;
  expect(meter.getAttribute('aria-label')).toBe('Budget');
  expect(meter.getAttribute('aria-valuetext')).toBe('Food 40%, Transport 30%, Bills 20%, Other 10%');
  expect(meter.getAttribute('aria-valuenow')).toBe(meter.getAttribute('aria-valuemax'));
  await expectNoAxeViolations(view.container);
});

test('forced colors keep the segments visible', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Meter segments={budget} label="Budget" />);
  for (const el of segments()) expect(fill(el)).toBe(color('CanvasText'));
});

test('with a max, the segments fill their share of it and the rest is track', async () => {
  const spent = [0.2, 0.15, 0.14, 0.12].map((value, i) => ({ label: `Part ${i}`, value }));
  await render(<Meter segments={spent} max={1} label="Budget" />);
  const meter = document.querySelector<HTMLElement>('.a-meter')!;
  const bar = meter.getBoundingClientRect();
  const rects = segments().map((el) => el.getBoundingClientRect());
  expect(rects).toHaveLength(4);
  expect(rects.reduce((sum, rect) => sum + rect.width, 0)).toBeCloseTo(bar.width * 0.61, 0);
  expect(rects[3]!.right).toBeLessThan(bar.right);
  expect(fill(meter)).toBe(color('var(--fill-secondary)'));
  expect(Number(meter.getAttribute('aria-valuemax'))).toBe(1);
  expect(Number(meter.getAttribute('aria-valuenow'))).toBeCloseTo(0.61);
});

test('a total past max still fits the bar', async () => {
  await render(<Meter segments={[{ label: 'A', value: 3 }, { label: 'B', value: 1 }]} max={2} label="Over" />);
  const meter = document.querySelector('.a-meter')!;
  expect(segments()[1]!.getBoundingClientRect().right).toBeCloseTo(meter.getBoundingClientRect().right, 1);
  expect(meter.getAttribute('aria-valuemax')).toBe('4');
});

test('empty segments are left out, so they take no gap', async () => {
  await render(
    <Meter
      segments={[{ label: 'A', value: 1 }, { label: 'B', value: 0 }, { label: 'C', value: 1 }]}
      label="Sparse"
    />,
  );
  expect(segments()).toHaveLength(2);
  expect(document.querySelector('.a-meter')!.getAttribute('aria-valuetext')).toBe('A 50%, C 50%');
});

test('two segments may share a label', async () => {
  const error = vi.spyOn(console, 'error').mockImplementation(() => {});
  try {
    await render(<Meter segments={[{ label: 'A', value: 1 }, { label: 'A', value: 1 }]} label="Twins" />);
    expect(segments()).toHaveLength(2);
    expect(error).not.toHaveBeenCalled();
  } finally {
    error.mockRestore();
  }
});

test('when a segment has both, the hue wins and dev warns', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  try {
    await render(<Meter segments={[{ label: 'A', value: 1, tone: 'critical', hue: 'teal' }]} label="Both" />);
    expect(fill(segments()[0]!)).toBe(color('var(--hue-teal)'));
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('hue takes precedence'));
  } finally {
    warn.mockRestore();
  }
});
