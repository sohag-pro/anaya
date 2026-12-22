import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { Icon, iconNames, iconSizes } from '../index';
import spriteUrl from './sprite.svg?url';

const sources = import.meta.glob('./svg/*.svg', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

function find(selector: string): Element {
  const el = document.querySelector(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('iconNames lists every source file, sorted', () => {
  const fromFiles = Object.keys(sources)
    .map((path) => path.replace('./svg/', '').replace('.svg', ''))
    .sort();
  expect(iconNames).toHaveLength(39);
  expect(iconNames).toContain('missions');
  expect(iconNames).toContain('close');
  expect(iconNames).toContain('chevron-right');
  expect([...iconNames]).toEqual(fromFiles);
});

test('Icon is decorative by default and sized from the context token', async () => {
  await render(<Icon name="inbox" />);
  const svg = find('svg.a-icon');
  expect(svg.getAttribute('aria-hidden')).toBe('true');
  expect(svg.getAttribute('focusable')).toBe('false');
  expect(svg.hasAttribute('data-size')).toBe(false);
  expect(find('svg.a-icon use').getAttribute('href')).toMatch(/#inbox$/);
  const style = getComputedStyle(svg);
  expect(style.width).toBe('16px');
  expect(style.strokeWidth).toBe('1.75px');
});

test('Icon sizes follow the size prop', async () => {
  const view = await render(<Icon name="inbox" size="xl" />);
  expect(getComputedStyle(find('svg.a-icon')).width).toBe('24px');
  expect(iconSizes).toEqual(['xs', 'sm', 'md', 'lg', 'xl']);
  await view.rerender(<Icon name="inbox" size="xs" />);
  expect(getComputedStyle(find('svg.a-icon')).width).toBe('13px');
});

test('Icon with a label is an image with an accessible name', async () => {
  const view = await render(<Icon name="inbox" label="Inbox" />);
  const svg = find('svg.a-icon');
  expect(svg.getAttribute('role')).toBe('img');
  expect(svg.hasAttribute('aria-hidden')).toBe(false);
  await expect.element(view.getByRole('img', { name: 'Inbox' })).toBeInTheDocument();
  await expectNoAxeViolations(view.container);
});

test('the sprite holds one symbol per name and keeps stroke="none"', async () => {
  const text = await (await fetch(spriteUrl)).text();
  const ids = [...text.matchAll(/<symbol id="([^"]+)"/g)].map((match) => match[1]);
  expect(ids).toEqual([...iconNames]);
  expect(text).toContain('<symbol id="inbox"');
  const count = (value: string) => value.match(/stroke="none"/g)?.length ?? 0;
  const expected = Object.values(sources).reduce((sum, source) => sum + count(source), 0);
  expect(expected).toBeGreaterThan(0);
  expect(count(text)).toBe(expected);
});

test('the close icon renders a use that references #close', async () => {
  await render(<Icon name="close" />);
  expect(find('svg.a-icon use').getAttribute('href')).toMatch(/#close$/);
});
