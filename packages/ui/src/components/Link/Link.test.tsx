import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Link, linkOptions } from './Link';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('the option list holds the variants', () => {
  expect(linkOptions).toEqual({ variant: ['inline', 'standalone'] });
  expect(Link.options).toBe(linkOptions);
});

test('a link is inline by default: link color, underlined, inherited size', async () => {
  await render(
    <p style={{ fontSize: '19px' }}>
      Read <Link href="#a">the note</Link>
    </p>,
  );
  const el = find('a.a-link');
  expect(el.dataset.variant).toBe('inline');
  const style = getComputedStyle(el);
  expect(style.color).toBe(resolve('var(--text-link)', 'color'));
  expect(style.textDecorationLine).toBe('underline');
  expect(style.fontSize).toBe('19px');
  expect(el.querySelector('.a-icon')).toBeNull();
});

test('a standalone link has callout type, no underline and a trailing chevron', async () => {
  await render(
    <Link variant="standalone" href="#a">
      Show all
    </Link>,
  );
  const el = find('a.a-link');
  const style = getComputedStyle(el);
  expect(style.fontSize).toBe('12.5px');
  expect(style.textDecorationLine).toBe('none');
  expect(style.color).toBe(resolve('var(--accent-ink)', 'color'));
  const icon = find('a.a-link .a-icon');
  expect(getComputedStyle(icon).width).toBe('13px');
  expect(el.lastElementChild).toBe(icon);
  expect(icon.getBoundingClientRect().left).toBeGreaterThan(find('.a-link-label').getBoundingClientRect().left);
});

test('a standalone link puts its own icon before the label', async () => {
  await render(
    <Link variant="standalone" icon="plus" href="#a">
      New task
    </Link>,
  );
  const el = find('a.a-link');
  expect(el.querySelectorAll('.a-icon')).toHaveLength(2);
  expect(el.firstElementChild?.classList.contains('a-icon')).toBe(true);
});

test('keyboard focus draws the ring', async () => {
  await render(<Link href="#a">Open</Link>);
  await userEvent.tab();
  const el = find('a.a-link');
  expect(el.hasAttribute('data-focus-visible')).toBe(true);
  const style = getComputedStyle(el);
  expect(style.outlineStyle).toBe('solid');
  expect(style.outlineColor).toBe(resolve('var(--accent-ink)', 'color'));
  expect(style.outlineOffset).toBe('2px');
});

test('a disabled link is marked and dimmed', async () => {
  await render(
    <Link variant="standalone" isDisabled>
      Show all
    </Link>,
  );
  const el = find('.a-link');
  expect(el.hasAttribute('data-disabled')).toBe(true);
  expect(getComputedStyle(el).opacity).toBe('0.4');
});

test('pressing a link calls onPress', async () => {
  let pressed = 0;
  await render(
    <Link variant="standalone" onPress={() => pressed++}>
      Show all
    </Link>,
  );
  await page.getByRole('link', { name: 'Show all' }).click();
  expect(pressed).toBe(1);
});

test('both variants pass axe', async () => {
  await render(
    <div>
      <p>
        See <Link href="#a">the invoice</Link>.
      </p>
      <Link variant="standalone" href="#b">
        Show all
      </Link>
    </div>,
  );
  await expectNoAxeViolations(document.body);
});
