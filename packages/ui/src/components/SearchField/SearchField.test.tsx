import { useState } from 'react';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Toolbar } from '../Toolbar/Toolbar';
import { SearchField } from './SearchField';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('at 1280 the glass field is a 206 by 32 capsule on clear material', async () => {
  await page.viewport(1280, 800);
  await render(<SearchField aria-label="Search" placeholder="Search" />);
  const el = find('.a-search-field');
  expect(el.dataset.material).toBe('clear');
  expect(el.dataset.variant).toBe('glass');
  const box = el.getBoundingClientRect();
  expect(box.width).toBe(206);
  expect(box.height).toBe(32);
  expect(getComputedStyle(el).borderTopLeftRadius).toBe(resolve('var(--radius-control)', 'border-top-left-radius'));
  expect(SearchField.options).toEqual({ variant: ['glass', 'inline'] });
});

test('at 390 the glass field is a 44 circle until focused, then fills the line', async () => {
  await page.viewport(390, 800);
  await render(
    <div style={{ inlineSize: 300 }}>
      <SearchField aria-label="Search" placeholder="Search" />
    </div>,
  );
  const el = find('.a-search-field');
  const input = find('.a-search-field-input');
  const box = el.getBoundingClientRect();
  expect([box.width, box.height]).toEqual([44, 44]);
  expect(getComputedStyle(input).opacity).toBe('0');
  expect(el.querySelector('.a-icon')!.getAttribute('aria-hidden')).toBe('true');

  input.focus();
  await expect.poll(() => input.hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(input).opacity).toBe('1');
  expect(el.getBoundingClientRect().width).toBe(300);
});

test('the inline field shows --field-border on every side at the same height', async () => {
  await page.viewport(1280, 800);
  await render(<SearchField variant="inline" aria-label="Search" />);
  const el = find('.a-search-field');
  const style = getComputedStyle(el);
  const border = resolve('var(--field-border)', 'border-top-color');
  for (const side of ['top', 'right', 'bottom', 'left'] as const) {
    expect(style.getPropertyValue(`border-${side}-color`)).toBe(border);
    expect(style.getPropertyValue(`border-${side}-width`)).toBe('1px');
  }
  expect(el.getBoundingClientRect().height).toBe(32);
});

test('typing sets the controlled value and Escape clears it', async () => {
  await page.viewport(1280, 800);
  const onChange = vi.fn();
  function Controlled() {
    const [value, setValue] = useState('');
    return (
      <SearchField
        aria-label="Search"
        value={value}
        onChange={(next) => {
          onChange(next);
          setValue(next);
        }}
      />
    );
  }
  await render(<Controlled />);
  const input = find('.a-search-field-input') as HTMLInputElement;
  await userEvent.click(input);
  await userEvent.keyboard('needs');
  expect(input.value).toBe('needs');
  expect(onChange).toHaveBeenLastCalledWith('needs');
  await userEvent.keyboard('{Escape}');
  expect(input.value).toBe('');
  expect(onChange).toHaveBeenLastCalledWith('');
});

test('the root carries the label and the field is axe-clean in a toolbar', async () => {
  await page.viewport(1280, 800);
  await render(
    <Toolbar>
      <SearchField aria-label="Search" placeholder="Search" />
    </Toolbar>,
  );
  expect(find('.a-search-field').getAttribute('aria-label') ?? find('.a-search-field-input').getAttribute('aria-label')).toBe('Search');
  await expectNoAxeViolations(document.body);
});
