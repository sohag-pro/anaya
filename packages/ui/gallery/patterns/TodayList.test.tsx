import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { todayItems } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { TodayList } from './TodayList';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './TodayList.tsx?raw';

const rows = () => [...document.querySelectorAll('.a-list-item')];

test('renders four check rows and the birthday, with only the due task in critical', async () => {
  const view = await render(<TodayList items={todayItems} />);
  expect(rows()).toHaveLength(5);
  expect(document.querySelectorAll('.a-check-circle')).toHaveLength(4);
  expect(rows()[4]!.querySelector('.a-check-circle')).toBeNull();
  expect(rows()[4]!.textContent).toBe("Nadia's birthdayThursday");
  expect(rows()[0]!.textContent).toBe('Renew car registrationToday');
  expect(rows().map((row) => row.querySelector('.a-list-row-trailing .a-text')!.getAttribute('data-color'))).toEqual([
    'critical', 'secondary', 'secondary', 'secondary', 'secondary',
  ]);
  await expectNoAxeViolations(view.container);
});

test('a check circle ticks only its own task', async () => {
  await render(<TodayList items={todayItems} />);
  const box = page.getByRole('button', { name: 'Complete Pay electricity bill' });
  await userEvent.click(box);
  expect(box.element().getAttribute('aria-pressed')).toBe('true');
  expect(document.querySelectorAll('[aria-pressed="true"]')).toHaveLength(1);
});

test('TodayList only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
