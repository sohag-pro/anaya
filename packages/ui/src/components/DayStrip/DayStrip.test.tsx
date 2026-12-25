import { afterEach, expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { DayStrip, type DayStripDay } from './DayStrip';
import { sampleDays } from './DayStrip.gallery';

const days = () => [...document.querySelectorAll<HTMLElement>('.a-day-strip-day')];
const fill = (el: HTMLElement) => getComputedStyle(el).backgroundColor;
const color = (value: string) => resolve(value, 'background-color');

const four: DayStripDay[] = [
  { date: '2026-12-22', tone: 'none', label: 'Tue 22 Dec: no data' },
  { date: '2026-12-23', tone: 'success', label: 'Wed 23 Dec: 100% up' },
  { date: '2026-12-24', tone: 'warning', label: 'Thu 24 Dec: 99.20% up, 1 outage' },
  { date: '2026-12-25', tone: 'critical', label: 'Fri 25 Dec: 94.10% up, 3 outages' },
];

afterEach(async () => {
  await emulateMedia({ 'forced-colors': 'none' });
});

test('the days share the width equally, 2 px apart and 28 px tall', async () => {
  await render(<DayStrip days={four} label="Uptime" />);
  const strip = document.querySelector('.a-day-strip-days')!.getBoundingClientRect();
  const rects = days().map((el) => el.getBoundingClientRect());
  expect(rects).toHaveLength(4);
  expect(rects[0]!.left).toBe(strip.left);
  expect(rects[3]!.right).toBeCloseTo(strip.right, 1);
  for (const rect of rects) {
    expect(rect.height).toBe(28);
    expect(rect.width).toBeCloseTo((strip.width - 3 * 2) / 4, 1);
  }
  for (let i = 1; i < rects.length; i++) expect(rects[i]!.left - rects[i - 1]!.right).toBeCloseTo(2, 1);
});

test('ninety days fit the width in order, oldest first', async () => {
  await render(<DayStrip days={sampleDays} label="Uptime" />);
  const rects = days().map((el) => el.getBoundingClientRect());
  expect(rects).toHaveLength(90);
  for (let i = 1; i < rects.length; i++) expect(rects[i]!.left).toBeGreaterThan(rects[i - 1]!.left);
  expect(rects[89]!.right).toBeCloseTo(document.querySelector('.a-day-strip-days')!.getBoundingClientRect().right, 1);
});

test('each day paints its tone, and an empty day the quiet fill', async () => {
  await render(<DayStrip days={four} label="Uptime" />);
  expect(days().map(fill)).toEqual(
    ['var(--fill-secondary)', 'var(--tone-success-solid)', 'var(--tone-warning-solid)', 'var(--tone-critical-solid)'].map(color),
  );
});

test('it is a labelled list whose items read each day, with a tooltip, and passes axe', async () => {
  const view = await render(<DayStrip days={four} label="Uptime, last 4 days" startLabel="4 days ago" endLabel="Today" />);
  const list = document.querySelector('[role="list"]')!;
  expect(list.getAttribute('aria-label')).toBe('Uptime, last 4 days');
  const items = [...list.querySelectorAll('li')];
  expect(items.map((item) => item.textContent)).toEqual(four.map((day) => day.label));
  expect(items.map((item) => item.title)).toEqual(four.map((day) => day.label));
  // The label text is in the tree for screen readers but takes no room
  const text = items[0]!.querySelector('.a-day-strip-text')!.getBoundingClientRect();
  expect(text.width * text.height).toBe(0);
  await expectNoAxeViolations(view.container);
});

test('the captions sit under the ends and are hidden from screen readers', async () => {
  await render(<DayStrip days={four} label="Uptime" startLabel="4 days ago" endLabel="Today" />);
  const captions = document.querySelector('.a-day-strip-captions')!;
  expect(captions.getAttribute('aria-hidden')).toBe('true');
  const [start, end] = [...captions.children].map((el) => el.getBoundingClientRect());
  const strip = document.querySelector('.a-day-strip-days')!.getBoundingClientRect();
  expect(start!.left).toBe(strip.left);
  expect(end!.right).toBeCloseTo(strip.right, 1);
  expect(start!.top).toBeGreaterThan(strip.bottom);
  expect(getComputedStyle(captions).color).toBe(resolve('var(--text-secondary)', 'color'));
});

test('without captions nothing is drawn under the bars', async () => {
  await render(<DayStrip days={four} label="Uptime" />);
  expect(document.querySelector('.a-day-strip-captions')).toBeNull();
});

test('forced colors give every state its own look', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<DayStrip days={four} label="Uptime" />);
  const [none, success, warning, critical] = days();
  expect(fill(none!)).toBe(color('GrayText'));
  expect(fill(success!)).toBe(color('CanvasText'));
  expect(fill(warning!)).toBe(color('Canvas'));
  expect(getComputedStyle(warning!).borderTopWidth).toBe('1px');
  expect(getComputedStyle(warning!).borderTopColor).toBe(resolve('CanvasText', 'color'));
  expect(fill(critical!)).toBe(color('Highlight'));
});
