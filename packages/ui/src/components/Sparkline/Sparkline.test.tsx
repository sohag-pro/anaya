import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Sparkline } from './Sparkline';
import { sampleCharge } from './Sparkline.gallery';

const svg = () => document.querySelector<SVGSVGElement>('.a-sparkline')!;
const line = () => document.querySelector('.a-sparkline-line')!;

test('it is one image named by its label, and passes axe', async () => {
  const view = await render(<Sparkline label="Charge, falling" points={sampleCharge} />);
  expect(svg().getAttribute('role')).toBe('img');
  expect(svg().getAttribute('aria-label')).toBe('Charge, falling');
  const rect = svg().getBoundingClientRect();
  expect([rect.width, rect.height]).toEqual([48, 14]);
  await expectNoAxeViolations(view.container);
});

test('the line spans the full range and breaks at a gap', async () => {
  await render(<Sparkline label="Trend" points={[2, 4, null, 0, 1]} />);
  expect(line().getAttribute('d')).toBe('M0,50L25,0M75,100L100,75');
});

test('a lone reading draws as a dot and a flat line sits in the middle', async () => {
  await render(<Sparkline label="Trend" points={[null, 3, null, 3, 3]} />);
  expect(line().getAttribute('d')).toBe('M25,50L25,50M75,50L100,50');
});

test.each([
  [undefined, 'var(--chart-mark)'],
  ['info', 'var(--tone-info-solid)'],
  ['critical', 'var(--tone-critical-mark)'],
] as const)('tone %s strokes the line in %s', async (tone, token) => {
  await render(<Sparkline label="Trend" points={[1, 2, 3]} tone={tone} />);
  expect(getComputedStyle(line()).stroke).toBe(resolve(token));
});
