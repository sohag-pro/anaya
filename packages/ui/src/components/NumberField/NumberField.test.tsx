import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Form } from '../Form/Form';
import { NumberField } from './NumberField';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const input = () => find<HTMLInputElement>('.a-number-field-input');
const group = () => find('.a-number-field-group');
const minutes: Intl.NumberFormatOptions = { style: 'unit', unit: 'minute', unitDisplay: 'long' };

test('a labelled field with the text field look, a minus and a plus button at its end', async () => {
  await page.viewport(1280, 800);
  await render(<NumberField label="Remind me before" defaultValue={15} formatOptions={minutes} description="Before the event starts." />);
  const field = page.getByRole('textbox', { name: 'Remind me before' }).element();
  expect(field).toBe(input());
  expect(input().value).toBe('15 minutes');
  const decrease = page.getByRole('button', { name: /Decrease/ }).element();
  const increase = page.getByRole('button', { name: /Increase/ }).element();
  expect(decrease.getBoundingClientRect().right).toBeLessThanOrEqual(increase.getBoundingClientRect().left);
  expect(increase.getBoundingClientRect().right).toBeCloseTo(group().getBoundingClientRect().right - 1, 0);
  expect(decrease.getBoundingClientRect().width).toBeGreaterThanOrEqual(24);
  expect(group().getBoundingClientRect().height).toBe(32);
  expect(getComputedStyle(group()).borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  const description = find('.a-number-field-description').getBoundingClientRect();
  expect(description.bottom).toBeLessThanOrEqual(group().getBoundingClientRect().top);
});

test('the buttons and the arrow keys step by step and stop at the limits', async () => {
  const onChange = vi.fn();
  await render(<NumberField label="Remind me before" defaultValue={110} minValue={0} maxValue={120} step={5} onChange={onChange} />);
  await userEvent.click(page.getByRole('button', { name: /Increase/ }));
  expect(onChange).toHaveBeenLastCalledWith(115);
  input().focus();
  await userEvent.keyboard('{ArrowUp}');
  expect(onChange).toHaveBeenLastCalledWith(120);
  await expect.poll(() => page.getByRole('button', { name: /Increase/ }).element().hasAttribute('data-disabled')).toBe(true);
  await userEvent.keyboard('{ArrowDown}');
  expect(onChange).toHaveBeenLastCalledWith(115);
  await userEvent.click(page.getByRole('button', { name: /Decrease/ }));
  expect(onChange).toHaveBeenLastCalledWith(110);
});

test('typed text is parsed on blur and kept within the limits', async () => {
  const onChange = vi.fn();
  await render(<NumberField label="Guests" minValue={1} maxValue={12} onChange={onChange} />);
  await userEvent.click(input());
  await userEvent.keyboard('40');
  input().blur();
  expect(onChange).toHaveBeenLastCalledWith(12);
  expect(input().value).toBe('12');
});

test('Tab reaches only the input, and the box draws the focus ring', async () => {
  await render(
    <>
      <NumberField label="Guests" defaultValue={2} />
      <NumberField label="Rooms" defaultValue={1} />
    </>,
  );
  await userEvent.tab();
  expect(document.activeElement).toBe(input());
  await expect.poll(() => group().hasAttribute('data-focus-within')).toBe(true);
  expect(getComputedStyle(group()).outlineWidth).toBe('3px');
  await userEvent.tab();
  expect(document.activeElement).toBe(document.querySelectorAll('.a-number-field-input')[1]);
});

test('errorMessage marks it invalid, describes it and does not stop the submit', async () => {
  const onSubmit = vi.fn();
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <NumberField label="Guests" name="guests" defaultValue={0} errorMessage="Invite at least one guest." />
      <button type="submit">Save</button>
    </form>,
  );
  expect(input().getAttribute('aria-invalid')).toBe('true');
  const error = find('.a-number-field-error');
  expect(input().getAttribute('aria-describedby')!.split(' ')).toContain(error.id);
  expect(getComputedStyle(group()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('the form gets the number itself under its name', async () => {
  let data: FormData | undefined;
  await render(
    <Form
      aria-label="Reminder"
      onSubmit={(event) => {
        event.preventDefault();
        data = new FormData(event.currentTarget);
      }}
    >
      <NumberField label="Remind me before" name="lead" defaultValue={15} formatOptions={minutes} />
      <button type="submit">Save</button>
    </Form>,
  );
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(data?.get('lead')).toBe('15');
});

test('Form validationErrors reach it by name', async () => {
  await render(
    <Form aria-label="Reminder" validationErrors={{ lead: 'Pick a time before the event.' }}>
      <NumberField label="Remind me before" name="lead" defaultValue={15} />
    </Form>,
  );
  expect(input().getAttribute('aria-invalid')).toBe('true');
  expect(find('.a-number-field-error').textContent).toBe('Pick a time before the event.');
});

test('a disabled field is dimmed and its buttons do nothing', async () => {
  const onChange = vi.fn();
  await render(<NumberField label="Guests" defaultValue={2} isDisabled onChange={onChange} />);
  expect(input().disabled).toBe(true);
  expect(getComputedStyle(find('.a-number-field')).opacity).toBe('0.4');
  await userEvent.click(page.getByRole('button', { name: /Increase/ }), { force: true });
  expect(onChange).not.toHaveBeenCalled();
});

test('in compact the box is 44 high and each button is 44 wide', async () => {
  await page.viewport(390, 844);
  await render(<NumberField label="Guests" defaultValue={2} />);
  expect(group().getBoundingClientRect().height).toBe(44);
  expect(find('.a-number-field-step').getBoundingClientRect().width).toBe(44);
  expect(getComputedStyle(input()).fontSize).toBe('17px');
});

test('axe finds no violations, valid or not', async () => {
  const view = await render(
    <>
      <NumberField label="Remind me before" defaultValue={15} formatOptions={minutes} description="Before the event starts." />
      <NumberField label="Guests" defaultValue={0} errorMessage="Invite at least one guest." />
      <NumberField label="Rooms" defaultValue={1} isDisabled />
    </>,
  );
  await expectNoAxeViolations(view.container);
});
