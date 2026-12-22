import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { budgetMonth } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { BudgetSummary } from './BudgetSummary';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './BudgetSummary.tsx?raw';

test('renders the month with a partly filled meter, its legend and the review row', async () => {
  const onReview = vi.fn();
  const view = await render(<BudgetSummary month={budgetMonth} onReview={onReview} />);
  const amount = document.querySelector('.a-text[data-variant="large-title"]')!;
  expect(amount.textContent).toBe('৳18,240');
  expect(view.container.textContent).toContain('of a ৳30,000 budget');
  const meter = document.querySelector('.a-meter')!;
  expect(meter.querySelectorAll('.a-meter-segment')).toHaveLength(4);
  expect(meter.getAttribute('aria-valuemax')).toBe('30000');
  expect(meter.getAttribute('aria-valuenow')).toBe('18240');
  const width = [...meter.querySelectorAll('.a-meter-segment')].reduce((sum, el) => sum + el.getBoundingClientRect().width, 0);
  expect(width / meter.getBoundingClientRect().width).toBeCloseTo(0.61, 1);
  expect([...document.querySelectorAll('.a-status-label')].map((el) => el.textContent)).toEqual([
    'Food ৳6,120', 'Transport ৳3,980', 'Bills ৳3,450', 'Other ৳4,690',
  ]);
  const row = document.querySelector<HTMLElement>('.a-list-row[data-interactive]')!;
  expect(row.textContent).toContain('2 expenses to review');
  await userEvent.click(page.elementLocator(row));
  expect(onReview).toHaveBeenCalledTimes(1);
  await expectNoAxeViolations(view.container);
});

test('BudgetSummary only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
