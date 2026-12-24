import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Checkbox } from './Checkbox';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const input = () => find<HTMLInputElement>('.a-checkbox input');
const box = () => find('.a-checkbox-box');
const glyph = () => box().querySelector('use')?.getAttribute('href')?.split('#')[1];

test('an empty box with a visible label that names the checkbox', async () => {
  await page.viewport(1280, 800);
  await render(<Checkbox>Stay signed in</Checkbox>);
  expect(page.getByRole('checkbox', { name: 'Stay signed in' }).element()).toBe(input());
  expect(input().checked).toBe(false);
  expect(glyph()).toBeUndefined();
  expect(getComputedStyle(box()).borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  expect(box().getBoundingClientRect().width).toBe(18);
  expect(find('.a-checkbox-button').getBoundingClientRect().height).toBeGreaterThanOrEqual(24);
});

test('a click on the label and the Space key both toggle it', async () => {
  const onChange = vi.fn();
  await render(<Checkbox onChange={onChange}>Stay signed in</Checkbox>);
  await userEvent.click(find('.a-checkbox-label'));
  expect(input().checked).toBe(true);
  expect(glyph()).toBe('check');
  expect(getComputedStyle(box()).backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  expect(getComputedStyle(box()).color).toBe(resolve('var(--accent-on)'));
  input().focus();
  await userEvent.keyboard(' ');
  expect(input().checked).toBe(false);
  expect(onChange.mock.calls).toEqual([[true], [false]]);
});

test('Tab reaches it and draws the focus ring around the box', async () => {
  await render(<Checkbox>Stay signed in</Checkbox>);
  await userEvent.tab();
  expect(document.activeElement).toBe(input());
  await expect.poll(() => find('.a-checkbox-button').hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(box()).outlineStyle).toBe('solid');
  expect(getComputedStyle(box()).outlineWidth).toBe('3px');
});

test('indeterminate shows a dash and reads as mixed', async () => {
  await render(<Checkbox isIndeterminate>All devices</Checkbox>);
  expect(input().indeterminate).toBe(true);
  expect(glyph()).toBe('minus');
  expect(find('.a-checkbox').hasAttribute('data-indeterminate')).toBe(true);
});

test('a disabled checkbox is dimmed and cannot be toggled', async () => {
  const onChange = vi.fn();
  await render(
    <Checkbox isDisabled onChange={onChange}>
      Require a code at sign-in
    </Checkbox>,
  );
  expect(input().disabled).toBe(true);
  expect(getComputedStyle(find('.a-checkbox')).opacity).toBe('0.4');
  await userEvent.click(find('.a-checkbox-label'), { force: true });
  expect(onChange).not.toHaveBeenCalled();
});

test('errorMessage marks it invalid, describes it and still lets the form submit', async () => {
  const onSubmit = vi.fn();
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <Checkbox name="saved" errorMessage="Confirm that you saved the codes.">
        I saved my recovery codes
      </Checkbox>
      <button type="submit">Continue</button>
    </form>,
  );
  expect(input().getAttribute('aria-invalid')).toBe('true');
  const error = find('.a-checkbox-error');
  expect(error.textContent).toBe('Confirm that you saved the codes.');
  expect(input().getAttribute('aria-describedby')!.split(' ')).toContain(error.id);
  expect(getComputedStyle(box()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  await userEvent.click(page.getByRole('button', { name: 'Continue' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('a checked box submits its name and value with the form', async () => {
  let data: FormData | undefined;
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        data = new FormData(event.currentTarget);
      }}
    >
      <Checkbox name="remember" value="yes" defaultSelected>
        Stay signed in
      </Checkbox>
      <button type="submit">Sign in</button>
    </form>,
  );
  await userEvent.click(page.getByRole('button', { name: 'Sign in' }));
  expect(data?.get('remember')).toBe('yes');
});

test('in compact the target is at least 44 high and wide while the box stays 18', async () => {
  await page.viewport(390, 844);
  await render(<Checkbox>On</Checkbox>);
  const target = find('.a-checkbox-button').getBoundingClientRect();
  expect(target.height).toBeGreaterThanOrEqual(44);
  expect(target.width).toBeGreaterThanOrEqual(44);
  expect(box().getBoundingClientRect().width).toBe(18);
});

test('under forced colors a checked box keeps a filled shape', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Checkbox defaultSelected>Stay signed in</Checkbox>);
  expect(getComputedStyle(box()).backgroundColor).toBe(resolve('Highlight', 'background-color'));
  await emulateMedia({ 'forced-colors': 'none' });
});

test('axe finds no violations in any state', async () => {
  const view = await render(
    <>
      <Checkbox>Stay signed in</Checkbox>
      <Checkbox isIndeterminate>All devices</Checkbox>
      <Checkbox isDisabled defaultSelected>
        Require a code
      </Checkbox>
      <Checkbox errorMessage="Confirm that you saved the codes.">I saved my recovery codes</Checkbox>
    </>,
  );
  await expectNoAxeViolations(view.container);
});
