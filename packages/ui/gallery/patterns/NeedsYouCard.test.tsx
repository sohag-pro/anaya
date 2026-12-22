import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { needsYouItems } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { NeedsYouCard } from './NeedsYouCard';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './NeedsYouCard.tsx?raw';

test('renders the plan approval with its two actions', async () => {
  const onPrimary = vi.fn();
  const onSecondary = vi.fn();
  const view = await render(<NeedsYouCard item={needsYouItems[0]!} onPrimary={onPrimary} onSecondary={onSecondary} />);
  const card = document.querySelector('.a-card')!;
  expect(card.querySelector('.a-symbol')!.getAttribute('data-hue')).toBe('purple');
  expect(card.querySelector('h3')!.textContent).toBe('Approve the plan for "Add CSV export to invoices"');
  expect(card.textContent).toContain('acme/billing #142. 5 tasks, about 38 agent calls.');
  const primary = page.getByRole('button', { name: 'Review plan' });
  const later = page.getByRole('button', { name: 'Later' });
  expect(primary.element().getAttribute('data-variant')).toBe('tinted');
  expect(later.element().getAttribute('data-variant')).toBe('plain');
  await userEvent.click(primary);
  expect(onPrimary).toHaveBeenCalledTimes(1);
  expect(onSecondary).not.toHaveBeenCalled();
  await userEvent.click(later);
  expect(onSecondary).toHaveBeenCalledTimes(1);
  await expectNoAxeViolations(view.container);
});

test('an item with one action renders one button', async () => {
  await render(<NeedsYouCard item={needsYouItems[1]!} />);
  expect([...document.querySelectorAll('button')].map((el) => el.textContent)).toEqual(['Reply']);
});

test('NeedsYouCard only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
