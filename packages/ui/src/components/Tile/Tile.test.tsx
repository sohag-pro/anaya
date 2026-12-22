import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Card } from '../Card/Card';
import { Dot } from '../Dot/Dot';
import { Symbol } from '../Symbol/Symbol';
import { Tile } from './Tile';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const power = (
  <Tile
    symbol={<Symbol icon="power" hue="green" />}
    label="Power"
    value="On grid"
    status={<Dot tone="success" />}
    detail="231 V. Backup battery ready."
  />
);

test('a tile shows label, value and detail with a leading symbol and a status dot beside the value', async () => {
  await render(<Card>{power}</Card>);
  expect(find('.a-tile-label').textContent).toBe('Power');
  expect(find('.a-tile-value').textContent).toBe('On grid');
  expect(find('.a-tile-detail').textContent).toBe('231 V. Backup battery ready.');
  expect(find('.a-tile-symbol .a-symbol').dataset.hue).toBe('green');
  expect(find('.a-tile-value .a-tile-status .a-dot').dataset.tone).toBe('success');
  expect(find('.a-tile').dataset.material).toBe('inset');
});

test('the value uses the title-3 type and the label and detail use secondary text', async () => {
  await render(<Card>{power}</Card>);
  const value = getComputedStyle(find('.a-tile-value'));
  const probe = document.createElement('span');
  probe.style.font = 'var(--type-title-3)';
  document.body.append(probe);
  const expected = getComputedStyle(probe);
  expect(value.fontSize).toBe(expected.fontSize);
  expect(value.fontWeight).toBe(expected.fontWeight);
  probe.remove();
  const secondary = resolve('var(--text-secondary)', 'color');
  expect(getComputedStyle(find('.a-tile-label')).color).toBe(secondary);
  expect(getComputedStyle(find('.a-tile-detail')).color).toBe(secondary);
});

test('inside a card the tile takes the concentric inset radius', async () => {
  await render(<Card>{power}</Card>);
  const radius = Number.parseFloat(getComputedStyle(find('.a-tile')).borderTopLeftRadius);
  expect(radius).toBeGreaterThan(0);
  expect(radius).toBeLessThan(22);
});

test('detail and status are optional', async () => {
  await render(<Tile symbol={<Symbol icon="power" hue="green" />} label="Power" value="On grid" />);
  expect(document.querySelector('.a-tile-detail')).toBeNull();
  expect(document.querySelector('.a-tile-status')).toBeNull();
});

test('axe finds no violations', async () => {
  const view = await render(<Card>{power}</Card>);
  await expectNoAxeViolations(view.container);
});
