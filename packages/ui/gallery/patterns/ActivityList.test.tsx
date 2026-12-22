import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { activityItems } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { ActivityList } from './ActivityList';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './ActivityList.tsx?raw';

test('renders four events on a timeline', async () => {
  const view = await render(<ActivityList items={activityItems} />);
  const events = [...document.querySelectorAll('.a-timeline-event')];
  expect(events.map((event) => event.textContent)).toEqual([
    'PR #880 merged into acme/api18 min ago',
    'Backup finished23 min ago',
    'Review posted on PR #8771 hr ago',
    'Power restored after a 14 min outageSaturday',
  ]);
  expect(events[0]!.querySelector('.a-dot')!.getAttribute('data-hue')).toBe('purple');
  await expectNoAxeViolations(view.container);
});

test('ActivityList only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
