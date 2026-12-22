import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Badge } from './Badge';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('a critical badge is a capsule on the critical solid with white text', async () => {
  await render(<Badge tone="critical">5</Badge>);
  const el = find('.a-badge');
  const style = getComputedStyle(el);
  expect(style.backgroundColor).toBe(resolve('var(--tone-critical-solid)', 'background-color'));
  expect(style.color).toBe('rgb(255, 255, 255)');
  expect(style.minWidth).toBe('18px');
  expect(style.minHeight).toBe('18px');
  const box = el.getBoundingClientRect();
  expect(box.width).toBeGreaterThanOrEqual(18);
  expect(box.height).toBeGreaterThanOrEqual(18);
  expect(parseFloat(style.borderTopLeftRadius)).toBeGreaterThanOrEqual(box.height / 2);
});

test('neutral is the default tone', async () => {
  await render(<Badge>2</Badge>);
  expect(getComputedStyle(find('.a-badge')).backgroundColor).toBe(resolve('var(--tone-neutral-solid)', 'background-color'));
});

test('the visible count is hidden from screen readers and a text equivalent follows', async () => {
  await render(<Badge label="unread">5</Badge>);
  const el = find('.a-badge');
  expect(el.querySelector('[aria-hidden="true"]')!.textContent).toBe('5');
  expect(find('.a-badge-text').textContent).toBe('5 unread');
});

test('without a label the equivalent is the count alone', async () => {
  await render(<Badge>5</Badge>);
  expect(find('.a-badge-text').textContent).toBe('5');
});

test('the text equivalent takes no room', async () => {
  await render(<Badge>5</Badge>);
  const box = find('.a-badge-text').getBoundingClientRect();
  expect(box.width).toBeLessThanOrEqual(1);
  expect(box.height).toBeLessThanOrEqual(1);
});

test('axe finds no violations', async () => {
  const view = await render(
    <>
      <Badge tone="critical" label="unread">5</Badge>
      <Badge>2</Badge>
    </>,
  );
  await expectNoAxeViolations(view.container);
});

test('under forced colors the capsule is drawn by a border', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Badge>5</Badge>);
  const style = getComputedStyle(find('.a-badge'));
  expect(style.borderTopStyle).toBe('solid');
  expect(style.borderTopWidth).toBe('1px');
  await emulateMedia({ 'forced-colors': 'none' });
});

test('the badge is the positioning context for its hidden text', async () => {
  await render(<Badge>5</Badge>);
  expect(getComputedStyle(find('.a-badge')).position).toBe('relative');
});
