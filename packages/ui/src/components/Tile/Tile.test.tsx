import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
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
  const cardRadius = Number.parseFloat(getComputedStyle(find('.a-card')).borderTopLeftRadius);
  expect(radius).toBeLessThan(cardRadius);
});

test('the status dot sits on the value row, after the value text', async () => {
  await render(<Card>{power}</Card>);
  const text = find('.a-tile-value > span:first-child').getBoundingClientRect();
  const dot = find('.a-tile-status .a-dot').getBoundingClientRect();
  expect(dot.left).toBeGreaterThan(text.right);
  expect(Math.abs(dot.top + dot.height / 2 - (text.top + text.height / 2))).toBeLessThan(text.height / 2);
});

test('the value is 15px on a wide screen and 17px on a compact one', async () => {
  await page.viewport(1280, 800);
  await render(<Card>{power}</Card>);
  expect(getComputedStyle(find('.a-tile-value')).fontSize).toBe('15px');
  await page.viewport(390, 844);
  expect(getComputedStyle(find('.a-tile-value')).fontSize).toBe('17px');
});

test('the symbol is one tile gap from the text, not two', async () => {
  await page.viewport(1280, 800);
  await render(<Card>{power}</Card>);
  const sym = find('.a-tile-symbol').getBoundingClientRect();
  const label = find('.a-tile-label').getBoundingClientRect();
  const gap = Number.parseFloat(getComputedStyle(find('.a-tile')).columnGap);
  expect(gap).toBeGreaterThan(0);
  expect(label.left - sym.right).toBeCloseTo(gap, 0);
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

test('a tile with an href is one link that keeps the inset surface', async () => {
  const view = await render(
    <Card>
      <Tile symbol={<Symbol icon="power" hue="green" />} label="Power" value="On grid" href="/power" />
    </Card>,
  );
  const link = page.getByRole('link', { name: /Power/ });
  await expect.element(link).toHaveAttribute('href', '/power');
  expect(find('.a-tile').tagName).toBe('A');
  expect(find('.a-tile').dataset.material).toBe('inset');
  await expectNoAxeViolations(view.container);
});
