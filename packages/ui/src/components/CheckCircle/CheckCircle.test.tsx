import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { CheckCircle } from './CheckCircle';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('unchecked is an empty ring, named by its label', async () => {
  await page.viewport(1280, 800);
  await render(<CheckCircle checked={false} onChange={() => undefined} label="Water the plants" />);
  const el = find('.a-check-circle');
  expect(el.getAttribute('aria-label')).toBe('Water the plants');
  expect(el.getAttribute('aria-pressed')).toBe('false');
  expect(el.querySelector('svg')).toBeNull();
  expect(getComputedStyle(el).backgroundColor).toBe('rgba(0, 0, 0, 0)');
  const box = el.getBoundingClientRect();
  expect([box.width, box.height]).toEqual([24, 24]);
  expect(getComputedStyle(el).borderTopLeftRadius).toBe('50%');
});

test('checked paints the accent with a check glyph', async () => {
  await render(<CheckCircle checked onChange={() => undefined} label="Done" />);
  const el = find('.a-check-circle');
  expect(el.getAttribute('aria-pressed')).toBe('true');
  expect(el.querySelector('svg use')!.getAttribute('href')).toMatch(/#check$/);
  expect(getComputedStyle(el).backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  expect(getComputedStyle(el).color).toBe(resolve('var(--accent-on)', 'color'));
});

test('a click and the Space key each ask for the next value', async () => {
  const onChange = vi.fn();
  await render(<CheckCircle checked={false} onChange={onChange} label="Done" />);
  await userEvent.click(find('.a-check-circle'));
  expect(onChange).toHaveBeenCalledTimes(1);
  expect(onChange).toHaveBeenLastCalledWith(true);
  find('.a-check-circle').focus();
  await userEvent.keyboard(' ');
  expect(onChange).toHaveBeenCalledTimes(2);
});

test('the hit area is 44 by 44 on compact while the circle stays 24', async () => {
  await page.viewport(390, 800);
  await render(<CheckCircle checked={false} onChange={() => undefined} label="Done" />);
  const el = find('.a-check-circle');
  const after = getComputedStyle(el, '::after');
  expect(el.getBoundingClientRect().width).toBe(24);
  expect(Number.parseFloat(after.width)).toBeGreaterThanOrEqual(44);
  expect(Number.parseFloat(after.height)).toBeGreaterThanOrEqual(44);
});

test('axe finds no violations', async () => {
  const view = await render(<CheckCircle checked={false} onChange={() => undefined} label="Done" />);
  await expectNoAxeViolations(view.container);
});
