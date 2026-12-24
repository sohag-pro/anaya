import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { Form } from '../Form/Form';
import { Select } from './Select';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const reminders = [
  { id: '15m', label: '15 minutes' },
  { id: '1h', label: '1 hour' },
  { id: '1d', label: '1 day', description: 'At 9:00 the day before' },
];

const trigger = () => find<HTMLButtonElement>('.a-select-trigger');
const frame = () => new Promise((resolveFrame) => requestAnimationFrame(() => requestAnimationFrame(resolveFrame)));

async function open(): Promise<void> {
  await userEvent.click(trigger());
  await vi.waitFor(() => expect(document.querySelector('[role="listbox"]')).not.toBeNull());
  await frame();
}

test('a labelled trigger with the text field look shows the selected label and a chevron', async () => {
  await page.viewport(1280, 800);
  await render(<Select label="Reminder time" items={reminders} defaultSelectedKey="1h" description="Before the event starts." />);
  const button = page.getByRole('button', { name: /Reminder time/ }).element();
  expect(button).toBe(trigger());
  expect(find('.a-select-value').textContent).toBe('1 hour');
  expect(trigger().querySelector('use')?.getAttribute('href')?.split('#')[1]).toBe('chevron-down');
  const style = getComputedStyle(trigger());
  expect(style.borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  expect(style.borderTopLeftRadius).toBe(getComputedStyle(document.documentElement).getPropertyValue('--radius-row').trim());
  expect(trigger().getBoundingClientRect().height).toBe(32);
  expect(find('.a-select-description').getBoundingClientRect().bottom).toBeLessThanOrEqual(trigger().getBoundingClientRect().top);
});

test('a placeholder shows while nothing is selected, in the secondary color', async () => {
  await render(<Select label="Repeat" placeholder="Choose how often" items={reminders} />);
  const value = find('.a-select-value');
  expect(value.textContent).toBe('Choose how often');
  expect(value.hasAttribute('data-placeholder')).toBe(true);
  expect(getComputedStyle(value).color).toBe(resolve('var(--text-secondary)'));
});

test('a click opens the list in the shell popover host, at least as wide as the trigger, with the selected row checked', async () => {
  await page.viewport(1280, 800);
  await render(
    <AppShell>
      <Select label="Reminder time" items={reminders} defaultSelectedKey="1h" />
    </AppShell>,
  );
  await open();
  const popover = find('.a-select-popover');
  expect(find('[data-anaya-overlay="popover"]').contains(popover)).toBe(true);
  expect(popover.getAttribute('data-material')).toBe('thick');
  expect(popover.getBoundingClientRect().width).toBeGreaterThanOrEqual(trigger().getBoundingClientRect().width - 1);
  const selected = page.getByRole('option', { name: /1 hour/ }).element();
  expect(selected.getAttribute('aria-selected')).toBe('true');
  expect(selected.querySelector('.a-select-item-check use')?.getAttribute('href')?.split('#')[1]).toBe('check');
  expect(page.getByRole('option', { name: /15 minutes/ }).element().querySelector('.a-select-item-check .a-icon')).toBeNull();
  expect(page.getByRole('option', { name: '1 day At 9:00 the day before' }).element()).toBeTruthy();
});

test('the keyboard opens the list, moves through it and picks an item', async () => {
  const onSelectionChange = vi.fn();
  await render(<Select label="Reminder time" items={reminders} defaultSelectedKey="15m" onSelectionChange={onSelectionChange} />);
  await userEvent.tab();
  expect(document.activeElement).toBe(trigger());
  await expect.poll(() => trigger().hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(trigger()).outlineWidth).toBe('3px');
  await userEvent.keyboard('{ArrowDown}');
  await vi.waitFor(() => expect(document.querySelector('[role="listbox"]')).not.toBeNull());
  await frame();
  await vi.waitFor(() => expect(document.activeElement?.textContent).toContain('15 minutes'));
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
  expect(onSelectionChange).toHaveBeenLastCalledWith('1d');
  await vi.waitFor(() => expect(document.querySelector('[role="listbox"]')).toBeNull());
  expect(document.activeElement).toBe(trigger());
  expect(find('.a-select-value').textContent).toBe('1 day');
});

test('Escape closes the list without changing the value', async () => {
  const onSelectionChange = vi.fn();
  await render(<Select label="Reminder time" items={reminders} defaultSelectedKey="1h" onSelectionChange={onSelectionChange} />);
  await open();
  await userEvent.keyboard('{ArrowDown}{Escape}');
  await vi.waitFor(() => expect(document.querySelector('[role="listbox"]')).toBeNull());
  expect(onSelectionChange).not.toHaveBeenCalled();
  expect(find('.a-select-value').textContent).toBe('1 hour');
});

test('the form gets the selected id under its name', async () => {
  let data: FormData | undefined;
  await render(
    <Form
      aria-label="Reminder"
      onSubmit={(event) => {
        event.preventDefault();
        data = new FormData(event.currentTarget);
      }}
    >
      <Select label="Reminder time" name="reminder" items={reminders} defaultSelectedKey="1d" />
      <button type="submit">Save</button>
    </Form>,
  );
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(data?.get('reminder')).toBe('1d');
});

test('an empty required select blocks the submit and shows the browser message', async () => {
  const onSubmit = vi.fn();
  await render(
    <Form
      aria-label="Reminder"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <Select label="Reminder time" name="reminder" placeholder="Choose a time" items={reminders} isRequired />
      <button type="submit">Save</button>
    </Form>,
  );
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(onSubmit).not.toHaveBeenCalled();
  await expect.poll(() => document.querySelector('.a-select-error')?.textContent ?? '').not.toBe('');
});

test('errorMessage marks it invalid, describes the trigger and does not stop the submit', async () => {
  const onSubmit = vi.fn();
  await render(
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <Select label="Reminder time" name="reminder" items={reminders} defaultSelectedKey="1h" isRequired errorMessage="That time has passed." />
      <button type="submit">Save</button>
    </form>,
  );
  expect(find('.a-select').hasAttribute('data-invalid')).toBe(true);
  const error = find('.a-select-error');
  expect(error.textContent).toBe('That time has passed.');
  expect(trigger().getAttribute('aria-describedby')!.split(' ')).toContain(error.id);
  expect(getComputedStyle(trigger()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  await userEvent.click(page.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('Form validationErrors reach it by name', async () => {
  await render(
    <Form aria-label="Reminder" validationErrors={{ reminder: 'Choose when to be reminded.' }}>
      <Select label="Reminder time" name="reminder" items={reminders} />
    </Form>,
  );
  expect(find('.a-select').hasAttribute('data-invalid')).toBe(true);
  expect(find('.a-select-error').textContent).toBe('Choose when to be reminded.');
});

test('a disabled select is dimmed and does not open', async () => {
  await render(<Select label="Reminder time" items={reminders} defaultSelectedKey="15m" isDisabled />);
  expect(trigger().disabled).toBe(true);
  expect(getComputedStyle(find('.a-select')).opacity).toBe('0.4');
  await userEvent.click(trigger(), { force: true });
  expect(document.querySelector('[role="listbox"]')).toBeNull();
});

test('in compact the trigger is 44 high with 17px text', async () => {
  await page.viewport(390, 844);
  await render(<Select label="Reminder time" items={reminders} defaultSelectedKey="15m" />);
  expect(trigger().getBoundingClientRect().height).toBe(44);
  expect(getComputedStyle(trigger()).fontSize).toBe('17px');
});

test('axe finds no violations, closed or open', async () => {
  const view = await render(
    <>
      <Select label="Reminder time" items={reminders} defaultSelectedKey="1h" description="Before the event starts." />
      <Select label="Repeat" placeholder="Choose how often" items={reminders} errorMessage="Choose how often." />
      <Select label="Snooze" items={reminders} isDisabled />
    </>,
  );
  await expectNoAxeViolations(view.container);
  await userEvent.click(document.querySelector<HTMLElement>('.a-select-trigger')!);
  await vi.waitFor(() => expect(document.querySelector('[role="listbox"]')).not.toBeNull());
  await expectNoAxeViolations(find('.a-select-popover'));
});
