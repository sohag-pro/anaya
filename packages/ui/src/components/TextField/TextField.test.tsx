import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { TextField } from './TextField';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const input = () => find<HTMLInputElement>('.a-text-field-input');

const describedBy = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent);

/** A native form that counts its submits without leaving the page. */
function form(onSubmit: () => void) {
  return (event: React.FormEvent) => {
    event.preventDefault();
    onSubmit();
  };
}

test('a labelled, bordered field of control height, with its description above the input', async () => {
  await page.viewport(1280, 800);
  await render(<TextField label="Email" type="email" description="We never share it." placeholder="sam@example.com" />);
  const label = find('.a-text-field-label');
  expect(label.tagName).toBe('LABEL');
  expect(input().labels?.[0]).toBe(label);
  expect(input().type).toBe('email');
  expect(input().placeholder).toBe('sam@example.com');
  expect(input().getAttribute('spellcheck')).toBe('false');
  expect(describedBy(input())).toEqual(['We never share it.']);
  const style = getComputedStyle(input());
  expect(style.borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  expect(style.borderTopWidth).toBe('1px');
  expect(input().getBoundingClientRect().height).toBe(32);
  const description = find('.a-text-field-description').getBoundingClientRect();
  expect(label.getBoundingClientRect().bottom).toBeLessThanOrEqual(description.top);
  expect(description.bottom).toBeLessThanOrEqual(input().getBoundingClientRect().top);
  expect(document.querySelector('.a-text-field-error')).toBeNull();
});

test('in compact the field is 44 high with 17px text', async () => {
  await page.viewport(390, 844);
  await render(<TextField label="Email" />);
  expect(input().getBoundingClientRect().height).toBe(44);
  expect(getComputedStyle(input()).fontSize).toBe('17px');
});

test('Tab reaches the field and shows the focus ring, a click on the label focuses it, and typing reports the value', async () => {
  const onChange = vi.fn();
  await render(<TextField label="Name" onChange={onChange} />);
  await userEvent.tab();
  expect(document.activeElement).toBe(input());
  await expect.poll(() => input().hasAttribute('data-focused')).toBe(true);
  expect(getComputedStyle(input()).outlineStyle).toBe('solid');
  expect(getComputedStyle(input()).outlineWidth).toBe('3px');
  input().blur();
  await userEvent.click(find('.a-text-field-label'));
  expect(document.activeElement).toBe(input());
  await userEvent.keyboard('Sam');
  expect(input().value).toBe('Sam');
  expect(onChange).toHaveBeenLastCalledWith('Sam');
});

test('errorMessage marks the field invalid, describes it and draws the critical border', async () => {
  await render(<TextField label="Email" errorMessage="Enter a full email address." />);
  expect(find('.a-text-field').hasAttribute('data-invalid')).toBe(true);
  expect(input().getAttribute('aria-invalid')).toBe('true');
  const error = find('.a-text-field-error');
  expect(error.textContent).toBe('Enter a full email address.');
  expect(describedBy(input())).toEqual(['Enter a full email address.']);
  expect(getComputedStyle(input()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  expect(getComputedStyle(error).color).toBe(resolve('var(--tone-critical-ink)'));
});

test('an errorMessage does not stop the form from submitting again', async () => {
  const onSubmit = vi.fn();
  await render(
    <form onSubmit={form(onSubmit)}>
      <TextField label="Email" name="email" isRequired defaultValue="sam@example.com" errorMessage="These details do not match." />
    </form>,
  );
  input().focus();
  await userEvent.keyboard('{Enter}');
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('an empty required field blocks the submit and shows the browser message', async () => {
  const onSubmit = vi.fn();
  await render(
    <form onSubmit={form(onSubmit)}>
      <TextField label="Email" name="email" isRequired />
    </form>,
  );
  input().focus();
  await userEvent.keyboard('{Enter}');
  expect(onSubmit).not.toHaveBeenCalled();
  await expect.poll(() => input().getAttribute('aria-invalid')).toBe('true');
  expect(find('.a-text-field-error').textContent).toBe(input().validationMessage);
});

test('a one-time code takes the numeric keypad, the autofill hint and six characters', async () => {
  await render(<TextField label="Code" name="code" inputMode="numeric" autoComplete="one-time-code" maxLength={6} />);
  expect(input().type).toBe('text');
  expect(input().inputMode).toBe('numeric');
  expect(input().autocomplete).toBe('one-time-code');
  await userEvent.click(input());
  await userEvent.keyboard('01234567');
  expect(input().value).toBe('012345');
});

test('a password can be pasted and keeps its autofill hint', async () => {
  await render(
    <>
      <TextField label="Source" defaultValue="correct horse battery staple" />
      <TextField label="Password" type="password" name="password" autoComplete="current-password" />
    </>,
  );
  const [source, password] = document.querySelectorAll<HTMLInputElement>('.a-text-field-input');
  expect(password!.type).toBe('password');
  expect(password!.autocomplete).toBe('current-password');
  await userEvent.click(source!);
  source!.select();
  await userEvent.copy();
  await userEvent.click(password!);
  await userEvent.paste();
  expect(password!.value).toBe('correct horse battery staple');
});

test('a disabled field is dimmed, skipped by Tab and ignores typing', async () => {
  await render(
    <>
      <TextField label="Email" isDisabled />
      <TextField label="Name" />
    </>,
  );
  const [disabled, next] = document.querySelectorAll<HTMLInputElement>('.a-text-field-input');
  expect(disabled!.disabled).toBe(true);
  expect(find('.a-text-field').hasAttribute('data-disabled')).toBe(true);
  expect(getComputedStyle(find('.a-text-field')).opacity).toBe('0.4');
  await userEvent.tab();
  expect(document.activeElement).toBe(next);
});

test('axe finds no violations, valid or not', async () => {
  const view = await render(
    <>
      <TextField label="Email" type="email" description="We never share it." />
      <TextField label="Password" type="password" errorMessage="Enter your password." />
      <TextField label="Name" isDisabled />
    </>,
  );
  await expectNoAxeViolations(view.container);
});
