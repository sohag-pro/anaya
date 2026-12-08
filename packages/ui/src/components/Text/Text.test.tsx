import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Text, textColors, textVariants, tones } from '../../index';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const regular = [
  ['large-title', '30px', '700'],
  ['title-1', '24px', '700'],
  ['title-2', '17px', '700'],
  ['title-3', '15px', '600'],
  ['headline', '13px', '600'],
  ['body', '13px', '400'],
  ['callout', '12.5px', '500'],
  ['subheadline', '12px', '400'],
  ['footnote', '11.5px', '400'],
  ['caption', '11px', '600'],
  ['caption-2', '10px', '600'],
] as const;

test('the option lists hold the 11 styles and the colors', () => {
  expect(textVariants).toEqual(regular.map(([name]) => name));
  expect(textColors).toEqual(['primary', 'secondary', 'tertiary', 'link', ...tones]);
  expect(Text.options).toEqual({ variant: textVariants, color: textColors });
});

test.each(regular)('%s is %s at weight %s on a regular screen', async (variant, size, weight) => {
  await render(<Text variant={variant}>Three decisions are waiting for you</Text>);
  const style = getComputedStyle(find('.a-text'));
  expect(find('.a-text').getAttribute('data-variant')).toBe(variant);
  expect(style.fontSize).toBe(size);
  expect(style.fontWeight).toBe(weight);
});

test('body is the default variant, and on a compact screen it is 17px with a 22px line', async () => {
  await render(<Text>Three decisions are waiting for you</Text>);
  expect(find('.a-text').getAttribute('data-variant')).toBe('body');
  await page.viewport(390, 844);
  const style = getComputedStyle(find('.a-text'));
  expect(style.fontSize).toBe('17px');
  expect(style.lineHeight).toBe('22px');
});

test('color maps to the system text and tone tokens', async () => {
  const view = await render(<Text color="secondary">Secondary</Text>);
  expect(getComputedStyle(find('.a-text')).color).toBe(resolve('var(--text-secondary)'));
  await view.rerender(<Text color="critical">Critical</Text>);
  expect(getComputedStyle(find('.a-text')).color).toBe(resolve('var(--tone-critical-ink)'));
  await view.rerender(<Text color="link">Link</Text>);
  expect(getComputedStyle(find('.a-text')).color).toBe(resolve('var(--text-link)'));
});

test('without a color the text inherits its parent color', async () => {
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = '[data-parent] { color: rgb(10 20 30); }';
  document.head.append(style);
  await render(
    <div data-parent>
      <Text>Inherited</Text>
    </div>,
  );
  expect(find('.a-text').hasAttribute('data-color')).toBe(false);
  expect(getComputedStyle(find('.a-text')).color).toBe('rgb(10, 20, 30)');
});

test('numeric gives tabular figures, and the other styles keep normal figures', async () => {
  const view = await render(<Text numeric>1,234.50</Text>);
  expect(getComputedStyle(find('.a-text')).fontVariantNumeric).toBe('tabular-nums');
  await view.rerender(<Text>1,234.50</Text>);
  expect(getComputedStyle(find('.a-text')).fontVariantNumeric).toBe('normal');
});

test('truncate keeps one line with an ellipsis, even in a block parent', async () => {
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = '[data-narrow] { inline-size: 100px; }';
  document.head.append(style);
  await render(
    <div data-narrow>
      <Text truncate>Three decisions are waiting for you, and a few more after that</Text>
    </div>,
  );
  const text = find('.a-text');
  const computed = getComputedStyle(text);
  expect(computed.overflow).toBe('hidden');
  expect(computed.textOverflow).toBe('ellipsis');
  expect(computed.whiteSpace).toBe('nowrap');
  expect(computed.display).toBe('block');
  expect(text.clientWidth).toBe(100);
  expect(text.scrollWidth).toBeGreaterThan(100);
});

test('as picks the element, and id passes through', async () => {
  await render(
    <Text as="h2" id="title">
      Today
    </Text>,
  );
  const heading = find('h2.a-text');
  expect(heading.id).toBe('title');
  expect(heading.tagName).toBe('H2');
});

test('Text passes axe in every color', async () => {
  const view = await render(
    <div>
      {textColors.map((color) => (
        <Text key={color} as="p" color={color === 'tertiary' ? undefined : color}>
          Three decisions are waiting for you
        </Text>
      ))}
    </div>,
  );
  await expectNoAxeViolations(view.container);
});
