import { CalendarDate, CalendarDateTime, parseZonedDateTime, type DateValue } from '@internationalized/date';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { DateTimeField } from './DateTimeField';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const group = () => find('.a-date-time-field-group');
const segments = () => [...document.querySelectorAll<HTMLElement>('.a-date-time-field-segment:not([data-type="literal"])')];
const segmentTypes = () => segments().map((s) => s.dataset.type);
const button = () => find<HTMLButtonElement>('.a-date-time-field-button');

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

test('a labelled, bordered field of control height with date and time segments and a calendar button', async () => {
  await page.viewport(1280, 800);
  await render(<DateTimeField label="Remind me at" description="In your time zone." defaultValue={new CalendarDateTime(2026, 3, 14, 9, 30)} />);
  const label = find('.a-date-time-field-label');
  expect(label.tagName).toBe('SPAN');
  expect(segmentTypes()).toEqual(['month', 'day', 'year', 'hour', 'minute', 'dayPeriod']);
  expect(segments().map((s) => s.textContent)).toEqual(['3', '14', '2026', '9', '30', 'AM']);
  expect(group().getAttribute('aria-labelledby')).toContain(label.id);
  expect(describedBy(segments()[0]!)).toContain('In your time zone.');
  const style = getComputedStyle(group());
  expect(style.borderTopColor).toBe(resolve('var(--field-border)', 'border-top-color'));
  expect(style.borderTopWidth).toBe('1px');
  expect(group().getBoundingClientRect().height).toBe(32);
  expect(button().getAttribute('aria-label')).toBe('Calendar');
  expect(button().getBoundingClientRect().height).toBe(32);
  expect(document.querySelector('.a-date-time-field-error')).toBeNull();
});

test('granularity day edits the date only', async () => {
  await render(<DateTimeField label="Due date" granularity="day" defaultValue={new CalendarDate(2026, 3, 14)} />);
  expect(segmentTypes()).toEqual(['month', 'day', 'year']);
});

test('hourCycle 24 drops the day period', async () => {
  await render(<DateTimeField label="Starts" hourCycle={24} defaultValue={new CalendarDateTime(2026, 3, 14, 17, 5)} />);
  expect(segmentTypes()).toEqual(['month', 'day', 'year', 'hour', 'minute']);
  expect(segments().at(-2)?.textContent).toBe('17');
});

test('in compact the field and its button are 44 high with 17px text', async () => {
  await page.viewport(390, 844);
  await render(<DateTimeField label="Starts" />);
  expect(group().getBoundingClientRect().height).toBe(44);
  expect(button().getBoundingClientRect().height).toBe(44);
  expect(button().getBoundingClientRect().width).toBe(44);
  expect(getComputedStyle(group()).fontSize).toBe('17px');
});

test('Tab reaches the first segment and rings the field, and typing fills the value', async () => {
  const onChange = vi.fn<(value: DateValue | null) => void>();
  await render(<DateTimeField label="Starts" onChange={onChange} />);
  await userEvent.tab();
  expect(document.activeElement).toBe(segments()[0]);
  await expect.poll(() => group().hasAttribute('data-focus-within')).toBe(true);
  expect(getComputedStyle(group()).outlineStyle).toBe('solid');
  expect(getComputedStyle(segments()[0]!).backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  await userEvent.keyboard('03142026');
  await userEvent.keyboard('0930');
  await userEvent.keyboard('P');
  expect(onChange).toHaveBeenLastCalledWith(new CalendarDateTime(2026, 3, 14, 21, 30));
});

test('a ZonedDateTime keeps its time zone through an edit', async () => {
  const onChange = vi.fn<(value: DateValue | null) => void>();
  await render(<DateTimeField label="Starts" hourCycle={24} defaultValue={parseZonedDateTime('2026-03-14T09:30[Asia/Dhaka]')} onChange={onChange} />);
  const minute = segments().find((s) => s.dataset.type === 'minute')!;
  await userEvent.click(minute);
  await userEvent.keyboard('45');
  const value = onChange.mock.lastCall?.[0];
  expect(value?.toString()).toBe('2026-03-14T09:45:00+06:00[Asia/Dhaka]');
});

test('the button opens a calendar in a thick glass popover, and picking a day sets it and closes', async () => {
  const onChange = vi.fn<(value: DateValue | null) => void>();
  await render(<DateTimeField label="Remind me at" defaultValue={new CalendarDateTime(2026, 3, 14, 9, 30)} onChange={onChange} />);
  await userEvent.click(button());
  const popover = await vi.waitFor(() => find('.a-date-time-field-popover'));
  expect(popover.classList.contains('a-surface')).toBe(true);
  expect(popover.dataset.material).toBe('thick');
  expect(find('.a-date-time-field-calendar-heading').textContent).toBe('March 2026');
  const selected = find('.a-date-time-field-calendar-cell[data-selected]');
  expect(selected.textContent).toBe('14');
  expect(getComputedStyle(selected).backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  const day20 = [...document.querySelectorAll<HTMLElement>('.a-date-time-field-calendar-cell:not([data-outside-month])')].find((c) => c.textContent === '20')!;
  await userEvent.click(day20);
  expect(onChange).toHaveBeenLastCalledWith(new CalendarDateTime(2026, 3, 20, 9, 30));
  await expect.poll(() => document.querySelector('.a-date-time-field-popover')).toBeNull();
});

test('minValue disables the earlier days', async () => {
  await render(<DateTimeField label="Due" defaultOpen defaultValue={new CalendarDateTime(2026, 3, 14, 9, 30)} minValue={new CalendarDateTime(2026, 3, 10)} />);
  const cells = [...document.querySelectorAll<HTMLElement>('.a-date-time-field-calendar-cell:not([data-outside-month])')];
  expect(cells.filter((c) => c.hasAttribute('data-disabled')).map((c) => c.textContent)).toEqual(['1', '2', '3', '4', '5', '6', '7', '8', '9']);
});

test('a name submits the value with the form', async () => {
  await render(
    <form>
      <DateTimeField label="Remind me at" name="remind_at" defaultValue={new CalendarDateTime(2026, 3, 14, 9, 30)} />
    </form>,
  );
  expect(new FormData(find<HTMLFormElement>('form')).get('remind_at')).toBe('2026-03-14T09:30:00');
});

test('errorMessage marks the field invalid, describes it and draws the critical border', async () => {
  await render(<DateTimeField label="Remind me at" errorMessage="Pick a time in the future." />);
  expect(find('.a-date-time-field').hasAttribute('data-invalid')).toBe(true);
  expect(segments()[0]!.getAttribute('aria-invalid')).toBe('true');
  const error = find('.a-date-time-field-error');
  expect(error.textContent).toBe('Pick a time in the future.');
  expect(describedBy(segments()[0]!)).toContain('Pick a time in the future.');
  expect(getComputedStyle(group()).borderTopColor).toBe(resolve('var(--tone-critical-ink)', 'border-top-color'));
  expect(getComputedStyle(error).color).toBe(resolve('var(--tone-critical-ink)'));
});

test('an errorMessage does not stop the form from submitting again', async () => {
  const onSubmit = vi.fn();
  await render(
    <form onSubmit={form(onSubmit)}>
      <DateTimeField label="Remind me at" name="remind_at" isRequired errorMessage="Pick a time in the future." />
      <button type="submit">Save</button>
    </form>,
  );
  await userEvent.click(find('button[type="submit"]'));
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

test('an empty required field blocks the submit', async () => {
  const onSubmit = vi.fn();
  await render(
    <form onSubmit={form(onSubmit)}>
      <DateTimeField label="Remind me at" name="remind_at" isRequired />
      <button type="submit">Save</button>
    </form>,
  );
  await userEvent.click(find('button[type="submit"]'));
  expect(onSubmit).not.toHaveBeenCalled();
  await expect.poll(() => find('.a-date-time-field').hasAttribute('data-invalid')).toBe(true);
  expect(find('.a-date-time-field-error').textContent).not.toBe('');
});

test('a disabled field is dimmed, its button is disabled and Tab skips it', async () => {
  await render(
    <>
      <DateTimeField label="Remind me at" isDisabled />
      <input aria-label="Next" />
    </>,
  );
  expect(find('.a-date-time-field').hasAttribute('data-disabled')).toBe(true);
  expect(getComputedStyle(find('.a-date-time-field')).opacity).toBe('0.4');
  expect(button().disabled).toBe(true);
  await userEvent.tab();
  expect(document.activeElement).toBe(find('input[aria-label="Next"]'));
});

test('axe finds no violations, closed or open, valid or not', async () => {
  const view = await render(
    <>
      <DateTimeField label="Starts" description="In your time zone." />
      <DateTimeField label="Remind me at" errorMessage="Pick a time in the future." />
      <DateTimeField label="Due" isDisabled />
      <DateTimeField label="Ends" defaultOpen defaultValue={new CalendarDateTime(2026, 3, 14, 9, 30)} />
    </>,
  );
  await expectNoAxeViolations(view.container);
  await expectNoAxeViolations(find('.a-date-time-field-popover'));
});
