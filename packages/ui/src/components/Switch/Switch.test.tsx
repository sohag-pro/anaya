import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Form } from '../Form/Form';
import { FormRow } from '../Form/FormRow';
import { Switch } from './Switch';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const input = () => find<HTMLInputElement>('.a-switch input');
const track = () => find('.a-switch-track');
const thumb = () => find('.a-switch-thumb');

test('a switch named by its label, with the track at the inline end of the row', async () => {
  await page.viewport(1280, 800);
  await render(
    <FormRow>
      <Switch>Show badges</Switch>
    </FormRow>,
  );
  const named = page.getByRole('switch', { name: 'Show badges' }).element();
  expect(named).toBe(input());
  expect(input().checked).toBe(false);
  const row = find('.a-form-row').getBoundingClientRect();
  const box = track().getBoundingClientRect();
  expect(row.right - box.right).toBeCloseTo(12, 0);
  expect(find('.a-switch-label').getBoundingClientRect().left - row.left).toBeCloseTo(12, 0);
  expect(box.width).toBe(40);
  expect(box.height).toBe(24);
  expect(getComputedStyle(track()).borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
});

test('a click on the label and the Space key both toggle it, and on fills the track with the accent', async () => {
  const onChange = vi.fn();
  await render(<Switch onChange={onChange}>Show badges</Switch>);
  const offStart = thumb().getBoundingClientRect().left;
  await userEvent.click(find('.a-switch-label'));
  expect(input().checked).toBe(true);
  expect(find('.a-switch').hasAttribute('data-selected')).toBe(true);
  expect(getComputedStyle(track()).backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  await expect.poll(() => thumb().getBoundingClientRect().left - offStart).toBe(16);
  input().focus();
  await userEvent.keyboard(' ');
  expect(input().checked).toBe(false);
  expect(onChange.mock.calls).toEqual([[true], [false]]);
});

test('Tab reaches it and draws the focus ring around the track', async () => {
  await render(<Switch>Show badges</Switch>);
  await userEvent.tab();
  expect(document.activeElement).toBe(input());
  await expect.poll(() => find('.a-switch-button').hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(track()).outlineStyle).toBe('solid');
  expect(getComputedStyle(track()).outlineWidth).toBe('3px');
});

test('a description sits under the label and describes the switch', async () => {
  await render(<Switch description="Asks for a code at each sign-in.">Require a code</Switch>);
  const description = find('.a-switch-description');
  expect(input().getAttribute('aria-describedby')!.split(' ')).toContain(description.id);
  expect(description.getBoundingClientRect().top).toBeGreaterThanOrEqual(find('.a-switch-label').getBoundingClientRect().bottom);
  expect(description.getBoundingClientRect().right).toBeLessThanOrEqual(track().getBoundingClientRect().left);
});

test('without a description or error the row is as tall as its label', async () => {
  await page.viewport(1280, 800);
  await render(<Switch>Show badges</Switch>);
  expect(find('.a-switch').getBoundingClientRect().height).toBe(find('.a-switch-label').getBoundingClientRect().height);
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
      <Switch name="backups" errorMessage="Turn this on to keep backups.">
        Back up every night
      </Switch>
      <button type="submit">Save</button>
    </form>,
  );
  expect(input().getAttribute('aria-invalid')).toBe('true');
  const error = find('.a-switch-error');
  expect(error.textContent).toBe('Turn this on to keep backups.');
  expect(input().getAttribute('aria-describedby')!.split(' ')).toContain(error.id);
  expect(getComputedStyle(track()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('Form validationErrors reach it by name', async () => {
  await render(
    <Form aria-label="Backups" validationErrors={{ backups: 'Backups need a destination first.' }}>
      <Switch name="backups">Back up every night</Switch>
    </Form>,
  );
  expect(input().getAttribute('aria-invalid')).toBe('true');
  expect(find('.a-switch-error').textContent).toBe('Backups need a destination first.');
});

test('an on switch submits its name and value with the form', async () => {
  let data: FormData | undefined;
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        data = new FormData(event.currentTarget);
      }}
    >
      <Switch name="sound" value="on" defaultSelected>
        Play a sound
      </Switch>
      <button type="submit">Save</button>
    </form>,
  );
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(data?.get('sound')).toBe('on');
});

test('a disabled switch is dimmed and cannot be toggled', async () => {
  const onChange = vi.fn();
  await render(
    <Switch isDisabled onChange={onChange}>
      Share usage data
    </Switch>,
  );
  expect(input().disabled).toBe(true);
  expect(getComputedStyle(find('.a-switch')).opacity).toBe('0.4');
  await userEvent.click(find('.a-switch-label'), { force: true });
  expect(onChange).not.toHaveBeenCalled();
});

test('in compact the row is at least 44 high and the track takes the phone size', async () => {
  await page.viewport(390, 844);
  await render(<Switch>On</Switch>);
  expect(find('.a-switch-label').getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
  expect(track().getBoundingClientRect().width).toBe(48);
  expect(track().getBoundingClientRect().height).toBe(28);
});

test('the thumb slides, and under reduce motion it jumps', async () => {
  await render(<Switch>Show badges</Switch>);
  expect(getComputedStyle(thumb()).transitionDuration).toBe('0.15s');
  await emulateMedia({ 'prefers-reduced-motion': 'reduce' });
  expect(getComputedStyle(thumb()).transitionDuration).toBe('0s');
  await emulateMedia({ 'prefers-reduced-motion': 'no-preference' });
});

test('under forced colors an on switch keeps a filled track', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Switch defaultSelected>Show badges</Switch>);
  expect(getComputedStyle(track()).backgroundColor).toBe(resolve('Highlight', 'background-color'));
  await emulateMedia({ 'forced-colors': 'none' });
});

test('axe finds no violations in any state', async () => {
  const view = await render(
    <>
      <Switch>Show badges</Switch>
      <Switch defaultSelected description="Asks for a code at each sign-in.">
        Require a code
      </Switch>
      <Switch isDisabled>Share usage data</Switch>
      <Switch errorMessage="Turn this on to keep backups.">Back up every night</Switch>
    </>,
  );
  await expectNoAxeViolations(view.container);
});
