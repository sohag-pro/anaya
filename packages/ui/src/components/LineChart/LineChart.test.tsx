import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { LineChart, type LineChartPoint } from './LineChart';
import { formatClock, sampleOutages, sampleVoltage } from './LineChart.gallery';

const minute = 60 * 1000;
const t0 = Date.UTC(2026, 11, 25, 10, 0);
const at = (m: number) => t0 + m * minute;

const five: LineChartPoint[] = [
  { t: at(0), v: 230 },
  { t: at(10), v: 232 },
  { t: at(20), v: null },
  { t: at(30), v: 228 },
  { t: at(40), v: 231 },
];

const plot = () => document.querySelector<HTMLElement>('.a-line-chart-plot')!;
const readout = () => document.querySelector('.a-line-chart-readout')!.textContent;
const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();

afterEach(async () => {
  await emulateMedia({ 'forced-colors': 'none' });
});

test('the plot fills the width, 160 px tall, and the line breaks at a gap', async () => {
  await render(<LineChart label="Voltage" points={five} unit="V" formatTime={formatClock} />);
  const root = box('.a-line-chart');
  const rect = box('.a-line-chart-plot');
  expect(rect.width).toBe(root.width);
  expect(rect.height).toBe(160);
  const d = document.querySelector('.a-line-chart-line')!.getAttribute('d')!;
  // Two runs: the readings before the gap and the readings after it
  expect(d.match(/M/g)).toHaveLength(2);
  expect(document.querySelector('.a-line-chart-area')!.getAttribute('d')!.match(/Z/g)).toHaveLength(2);
});

test('a lone reading between gaps still draws, as a dot', async () => {
  const lone: LineChartPoint[] = [{ t: at(0), v: null }, { t: at(10), v: 230 }, { t: at(20), v: null }];
  await render(<LineChart label="Voltage" points={lone} unit="V" />);
  expect(document.querySelector('.a-line-chart-line')!.getAttribute('d')).toMatch(/^M50,50L50,50$/);
});

test('the latest reading has a dot, and the readout shows it before any pointer arrives', async () => {
  await render(<LineChart label="Voltage" points={five} unit="V" formatTime={formatClock} />);
  expect(readout()).toBe('10:40 · 231 V');
  const dot = box('.a-line-chart-dot');
  const rect = box('.a-line-chart-plot');
  expect(dot.left + dot.width / 2).toBeCloseTo(rect.right, 0);
});

test('thresholds are dashed warning lines with their labels', async () => {
  await render(
    <LineChart label="Voltage" points={five} unit="V" min={200} max={260} thresholds={[{ value: 250, label: 'High 250 V' }]} />,
  );
  const line = document.querySelector('.a-line-chart-threshold')!;
  expect(Number(line.getAttribute('y1'))).toBeCloseTo((1 - 50 / 60) * 100, 1);
  expect(getComputedStyle(line).stroke).toBe(resolve('var(--tone-warning-mark)'));
  expect(getComputedStyle(line).strokeDasharray).not.toBe('none');
  const label = document.querySelector('.a-line-chart-threshold-label')!;
  expect(label.textContent).toBe('High 250 V');
  // The label sits just above its line
  expect(label.getBoundingClientRect().bottom).toBeCloseTo(box('.a-line-chart-plot').top + (160 * 10) / 60, 0);
});

test('ranges are shaded across the full height, and a very short one keeps a visible width', async () => {
  await render(<LineChart label="Voltage" points={sampleVoltage} unit="V" ranges={sampleOutages} />);
  const bands = [...document.querySelectorAll('.a-line-chart-range')].map((el) => el.getBoundingClientRect());
  const rect = box('.a-line-chart-plot');
  expect(bands).toHaveLength(2);
  for (const band of bands) expect(band.height).toBe(rect.height);
  // Forty minutes of a day
  expect(bands[0]!.width).toBeCloseTo((rect.width * 40) / (24 * 60), 0);
  // Two minutes of a day would be under a pixel
  expect(bands[1]!.width).toBe(3);
  expect(getComputedStyle(document.querySelector('.a-line-chart-range')!).backgroundColor).toBe(
    resolve('var(--tone-critical-tint)', 'background-color'),
  );
});

test('it is a labelled slider: arrows, Home and End move the readout, and gaps and ranges read out', async () => {
  const ranges = [{ from: at(15), to: at(25), label: 'Outage' }];
  await render(<LineChart label="Voltage" points={five} unit="V" ranges={ranges} formatTime={formatClock} />);
  const slider = plot();
  expect(slider.getAttribute('role')).toBe('slider');
  expect(slider.getAttribute('aria-label')).toBe('Voltage');
  await userEvent.tab();
  expect(document.activeElement).toBe(slider);
  await userEvent.keyboard('{Home}');
  expect(readout()).toBe('10:00 · 230 V');
  expect(slider.getAttribute('aria-valuetext')).toBe('10:00 · 230 V');
  expect(slider.getAttribute('aria-valuenow')).toBe('0');
  await userEvent.keyboard('{ArrowRight}{ArrowRight}');
  expect(readout()).toBe('10:20 · No data · Outage');
  expect(slider.hasAttribute('data-active')).toBe(true);
  await userEvent.keyboard('{End}{ArrowRight}');
  expect(slider.getAttribute('aria-valuenow')).toBe('4');
  await userEvent.keyboard('{ArrowLeft}');
  expect(readout()).toBe('10:30 · 228 V');
});

test('the pointer moves a crosshair to the nearest reading', async () => {
  await render(<LineChart label="Voltage" points={five} unit="V" formatTime={formatClock} />);
  const rect = box('.a-line-chart-plot');
  await userEvent.hover(plot(), { position: { x: rect.width * 0.27, y: 20 } });
  expect(readout()).toBe('10:10 · 232 V');
  const crosshair = document.querySelector('.a-line-chart-crosshair')!;
  expect(crosshair.getBoundingClientRect().left).toBeCloseTo(rect.left + rect.width / 4, 0);
  await expect.poll(() => getComputedStyle(crosshair).opacity).toBe('1');
  expect(document.querySelector('.a-line-chart-point')).not.toBeNull();
  await userEvent.unhover(plot());
  expect(readout()).toBe('10:40 · 231 V');
});

test('screen readers get one short summary, not a node per reading, and it passes axe', async () => {
  const view = await render(
    <LineChart
      label="Mains voltage"
      points={sampleVoltage}
      unit="V"
      thresholds={[{ value: 250, label: 'High 250 V' }]}
      ranges={sampleOutages}
      formatTime={formatClock}
      startLabel="24 hours ago"
      endLabel="Now"
    />,
  );
  const summary = document.getElementById(plot().getAttribute('aria-describedby')!)!;
  const values = sampleVoltage.flatMap((p) => (p.v === null ? [] : [p.v]));
  expect(summary.textContent).toContain(`Lowest ${Math.min(...values)} V, highest ${Math.max(...values)} V`);
  expect(summary.textContent).toContain('Thresholds: High 250 V.');
  expect(summary.textContent).toContain('2 ranges: Outage from 17:10 to 17:50; Outage from 05:20 to 05:22.');
  const area = summary.getBoundingClientRect();
  expect(area.width * area.height).toBe(0);
  // Only the slider, its summary and the text in the hidden rows: no element per reading
  expect(view.container.querySelectorAll('*').length).toBeLessThan(30);
  expect(document.querySelector('.a-line-chart-captions')!.getAttribute('aria-hidden')).toBe('true');
  await expectNoAxeViolations(view.container);
});

test('with no readings it says so', async () => {
  await render(<LineChart label="Voltage" points={[]} unit="V" />);
  expect(readout()).toBe('No data');
  expect(document.querySelector('.a-line-chart-summary')!.textContent).toBe('Voltage. No readings.');
});

test('forced colors draw the line in the text color', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<LineChart label="Voltage" points={five} unit="V" />);
  expect(getComputedStyle(document.querySelector('.a-line-chart-line')!).stroke).toBe(resolve('CanvasText'));
});
