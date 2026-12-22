import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { usageSession } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { UsageRings } from './UsageRings';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './UsageRings.tsx?raw';

test('renders three rings in a grid and the billing row', async () => {
  const view = await render(<UsageRings session={usageSession} />);
  const rings = [...document.querySelectorAll('.a-grid .a-progress-ring')];
  expect(rings.map((ring) => [ring.getAttribute('aria-label'), ring.getAttribute('aria-valuetext'), ring.getAttribute('data-hue')])).toEqual([
    ['Current session', '62%', 'blue'],
    ['This week, all models', '41%', 'teal'],
    ['This week, Opus', '28%', 'purple'],
  ]);
  for (const text of ['Resets in 1 hr 48 min', 'Resets Thursday 10:00', 'Using API credit, $4.18 today']) {
    expect(view.container.textContent).toContain(text);
  }
  await expectNoAxeViolations(view.container);
});

test('UsageRings only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
