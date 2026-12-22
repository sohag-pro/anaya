import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { homeTileRows } from '../content/overview';
import { expectCompositionOnly } from './source-scan';
import { HomeTiles } from './HomeTiles';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './HomeTiles.tsx?raw';

test('renders six tiles in a grid with the round-1 copy', async () => {
  const view = await render(<HomeTiles rows={homeTileRows} />);
  const tiles = [...document.querySelectorAll('.a-grid > .a-tile')];
  expect(tiles.map((tile) => tile.querySelector('.a-tile-value')!.textContent)).toEqual([
    'On grid', 'Online', 'Parked at home', 'Healthy', '23 min ago', 'All up',
  ]);
  expect(tiles[0]!.textContent).toBe('Power' + 'On grid' + '231 V. Backup battery ready. Last outage Saturday, 14 min');
  expect(tiles[5]!.textContent).toBe('Services' + 'All up' + '14 of 14');
  expect(tiles[0]!.querySelector('.a-symbol')!.getAttribute('data-hue')).toBe('yellow');
  await expectNoAxeViolations(view.container);
});

test('HomeTiles only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
