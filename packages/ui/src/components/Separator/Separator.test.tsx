import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Separator } from './Separator';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('a separator is an hr drawn in the separator color across the full width', async () => {
  await render(
    <div style={{ inlineSize: 200 }}>
      <Separator />
    </div>,
  );
  const el = find('hr.a-separator');
  const style = getComputedStyle(el);
  expect(style.borderTopColor).toBe(resolve('var(--separator)', 'border-top-color'));
  expect(style.borderTopWidth).toBe('1px');
  expect(el.getBoundingClientRect().width).toBe(200);
  expect(style.marginLeft).toBe('0px');
});

test('an inline inset adds the medium gap on both sides', async () => {
  await render(
    <div style={{ inlineSize: 200 }}>
      <Separator inset="inline" />
    </div>,
  );
  const el = find('hr.a-separator');
  const gap = resolve('var(--gap-md)', 'margin-left');
  expect(getComputedStyle(el).marginLeft).toBe(gap);
  expect(getComputedStyle(el).marginRight).toBe(gap);
  expect(el.getBoundingClientRect().width).toBe(200 - 2 * parseFloat(gap));
});

test('axe finds no violations', async () => {
  const view = await render(<Separator inset="inline" />);
  await expectNoAxeViolations(view.container);
});
