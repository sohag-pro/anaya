import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { BarChart, type BarChartBar } from './BarChart';
import { sampleHours } from './BarChart.gallery';

const four: BarChartBar[] = [
  { key: '0', value: 1, label: '00:00: 1.0 kWh' },
  { key: '1', value: 2, label: '01:00: 2.0 kWh' },
  { key: '2', value: null, label: '02:00: no data' },
  { key: '3', value: 4, tone: 'critical', label: '03:00: 4.0 kWh, over the limit' },
];

const bars = () => [...document.querySelectorAll<HTMLElement>('.a-bar-chart-bar')];
const fills = () => [...document.querySelectorAll<HTMLElement>('.a-bar-chart-fill')];
const readout = () => document.querySelector('.a-bar-chart-readout')!.textContent;

afterEach(async () => {
  await emulateMedia({ 'forced-colors': 'none' });
});

test('bars share the width and are as tall as their share of the largest value', async () => {
  await render(<BarChart label="Energy" bars={four} />);
  const strip = document.querySelector('.a-bar-chart-bars')!.getBoundingClientRect();
  expect(strip.height).toBe(96);
  const rects = bars().map((el) => el.getBoundingClientRect());
  for (const rect of rects) expect(rect.width).toBeCloseTo((strip.width - 3 * 2) / 4, 1);
  const heights = fills().map((el) => el.getBoundingClientRect().height);
  expect(heights[0]).toBeCloseTo(24, 1);
  expect(heights[1]).toBeCloseTo(48, 1);
  expect(heights[3]).toBeCloseTo(96, 1);
  // No data is a short stub
  expect(heights[2]).toBe(4);
  for (const fill of fills()) expect(fill.getBoundingClientRect().bottom).toBeCloseTo(strip.bottom, 1);
});

test('each bar paints its tone, and a bar with no data the quiet fill', async () => {
  await render(<BarChart label="Energy" bars={four} />);
  const color = (value: string) => resolve(value, 'background-color');
  expect(fills().map((el) => getComputedStyle(el).backgroundColor)).toEqual(
    ['var(--chart-mark)', 'var(--chart-mark)', 'var(--fill-secondary)', 'var(--tone-critical-mark)'].map(color),
  );
});

test('it is a labelled list of the bars, one tab stop, that arrow keys walk', async () => {
  await render(<BarChart label="Energy by hour" bars={four} />);
  const list = document.querySelector('[role="list"]')!;
  expect(list.getAttribute('aria-label')).toBe('Energy by hour');
  expect([...list.querySelectorAll('li')].map((li) => li.textContent)).toEqual(four.map((bar) => bar.label));
  expect(bars().map((bar) => bar.tabIndex)).toEqual([-1, -1, -1, 0]);
  // Before anything is read, the line shows the latest bar
  expect(readout()).toBe(four[3]!.label);
  await userEvent.tab();
  expect(document.activeElement).toBe(bars()[3]);
  await userEvent.keyboard('{Home}');
  expect(document.activeElement).toBe(bars()[0]);
  expect(readout()).toBe(four[0]!.label);
  await userEvent.keyboard('{ArrowRight}');
  expect(document.activeElement).toBe(bars()[1]);
  expect(bars().map((bar) => bar.tabIndex)).toEqual([-1, 0, -1, -1]);
  expect(readout()).toBe(four[1]!.label);
  await userEvent.keyboard('{End}');
  expect(document.activeElement).toBe(bars()[3]);
});

test('hovering a bar shows its label and steps the others back', async () => {
  await render(<BarChart label="Energy" bars={four} />);
  await userEvent.hover(bars()[1]!);
  expect(readout()).toBe(four[1]!.label);
  // The others fade back over a short transition
  await expect.poll(() => getComputedStyle(fills()[0]!).opacity).toBe(resolve('var(--bar-chart-rest-opacity)', 'opacity'));
  expect(getComputedStyle(fills()[1]!).opacity).toBe('1');
});

test('the captions sit under the ends and the middle, hidden from screen readers, and it passes axe', async () => {
  const view = await render(<BarChart label="Energy" bars={sampleHours} startLabel="00:00" midLabel="12:00" endLabel="24:00" />);
  const captions = document.querySelector('.a-bar-chart-captions')!;
  expect(captions.getAttribute('aria-hidden')).toBe('true');
  expect([...captions.children].map((el) => el.textContent)).toEqual(['00:00', '12:00', '24:00']);
  const text = document.querySelector('.a-bar-chart-text')!.getBoundingClientRect();
  expect(text.width * text.height).toBe(0);
  await expectNoAxeViolations(view.container);
});

test('forced colors give critical bars the highlight color', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<BarChart label="Energy" bars={four} />);
  const [plain, , none, critical] = fills();
  expect(getComputedStyle(plain!).backgroundColor).toBe(resolve('CanvasText', 'background-color'));
  expect(getComputedStyle(none!).backgroundColor).toBe(resolve('GrayText', 'background-color'));
  expect(getComputedStyle(critical!).backgroundColor).toBe(resolve('Highlight', 'background-color'));
});
