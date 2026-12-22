import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Section } from './Section';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const link = { href: '/inbox', label: 'Show all' };

test('the header holds the title, the count and a link at the inline end', async () => {
  await page.viewport(1280, 800);
  await render(<Section title="Needs you" count={3} link={link}><p>Body</p></Section>);
  expect(find('h2').textContent).toBe('Needs you');
  const count = find('.a-section-count');
  expect(count.textContent).toBe('3');
  expect(count.querySelector('.a-text')!.getAttribute('data-variant')).toBe('subheadline');
  expect(getComputedStyle(count).color).toBe(resolve('var(--text-secondary)', 'color'));
  const a = find('a.a-link');
  expect(a.getAttribute('href')).toBe('/inbox');
  expect(a.getAttribute('data-variant')).toBe('standalone');
  expect(a.querySelector('svg')).not.toBeNull();
  const header = find('.a-section-header').getBoundingClientRect();
  const box = a.getBoundingClientRect();
  expect(header.right - box.right).toBeLessThan(2);
  expect(box.left).toBeGreaterThan(count.getBoundingClientRect().right);
});

test('the title is title-2: 17px regular and 20px compact', async () => {
  await page.viewport(1280, 800);
  await render(<Section title="Modules"><p>Body</p></Section>);
  expect(getComputedStyle(find('h2')).fontSize).toBe('17px');
  await page.viewport(390, 800);
  expect(getComputedStyle(find('h2')).fontSize).toBe('20px');
});

test('a count of zero shows, an absent count does not', async () => {
  const view = await render(<Section title="A" count={0}><p>x</p></Section>);
  expect(find('.a-section-count').textContent).toBe('0');
  await view.rerender(<Section title="A"><p>x</p></Section>);
  expect(document.querySelector('.a-section-count')).toBeNull();
});

test('without a link there is no link', async () => {
  await render(<Section title="A"><p>x</p></Section>);
  expect(document.querySelector('a')).toBeNull();
});

test('the section renders its children after the header', async () => {
  await render(<Section title="A"><p id="body">Body</p></Section>);
  expect(find('.a-section').lastElementChild!.id).toBe('body');
});

test('axe finds no violations', async () => {
  const view = await render(<Section title="Needs you" count={3} link={link}><p>Body</p></Section>);
  await expectNoAxeViolations(view.container);
});
