import { useState } from 'react';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { SegmentedControl } from './SegmentedControl';

const all = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];

const ranges = [
  { id: 'day', label: 'Day' },
  { id: 'week', label: 'Week' },
  { id: 'month', label: 'Month' },
];

test('a named radio group of equal segments, with the selected one raised', async () => {
  await page.viewport(1280, 800);
  await render(<SegmentedControl label="Range" items={ranges} defaultSelectedKey="week" />);
  const group = page.getByRole('radiogroup', { name: 'Range' }).element();
  expect(group).toBe(document.querySelector('.a-segmented-control-group'));
  expect(document.querySelector('.a-segmented-control-label')).toBeNull();
  const week = page.getByRole('radio', { name: 'Week' }).element();
  expect(week.getAttribute('aria-checked')).toBe('true');
  const widths = all('.a-segmented-control-segment').map((el) => el.getBoundingClientRect().width);
  expect(new Set(widths).size).toBe(1);
  expect(getComputedStyle(week).backgroundColor).toBe(resolve('var(--selection-fill)', 'background-color'));
  expect(getComputedStyle(week).color).toBe(resolve('var(--accent-ink)'));
  expect(getComputedStyle(group).backgroundColor).toBe(resolve('var(--fill-quaternary)', 'background-color'));
  expect(week.getBoundingClientRect().height).toBe(28);
});

test('a click selects a segment and reports its key, and a second click keeps it selected', async () => {
  const onSelectionChange = vi.fn();
  await render(<SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" onSelectionChange={onSelectionChange} />);
  await userEvent.click(page.getByRole('radio', { name: 'Month' }));
  expect(onSelectionChange).toHaveBeenLastCalledWith('month');
  await userEvent.click(page.getByRole('radio', { name: 'Month' }));
  expect(page.getByRole('radio', { name: 'Month' }).element().getAttribute('aria-checked')).toBe('true');
  expect(onSelectionChange.mock.calls.every(([key]) => key === 'month')).toBe(true);
});

test('Tab enters the group as one stop, the arrow keys move and Space selects', async () => {
  function Controlled() {
    const [key, setKey] = useState('week');
    return <SegmentedControl label="Range" items={ranges} selectedKey={key} onSelectionChange={setKey} />;
  }
  await render(
    <>
      <Controlled />
      <button type="button">After</button>
    </>,
  );
  await userEvent.tab();
  const day = page.getByRole('radio', { name: 'Day' }).element();
  const week = page.getByRole('radio', { name: 'Week' }).element();
  const month = page.getByRole('radio', { name: 'Month' }).element();
  expect(document.activeElement).toBe(day);
  await expect.poll(() => day.hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(day).outlineWidth).toBe('3px');
  await userEvent.keyboard('{ArrowRight}{ArrowRight}');
  expect(document.activeElement).toBe(month);
  await userEvent.keyboard(' ');
  expect(month.getAttribute('aria-checked')).toBe('true');
  expect(week.getAttribute('aria-checked')).toBe('false');
  await userEvent.tab();
  expect(document.activeElement).toBe(page.getByRole('button', { name: 'After' }).element());
});

test('isLabelVisible shows the label above and names the group with it', async () => {
  await render(<SegmentedControl label="Show tasks as" isLabelVisible items={ranges} defaultSelectedKey="day" />);
  const label = document.querySelector<HTMLElement>('.a-segmented-control-label')!;
  expect(label.textContent).toBe('Show tasks as');
  const group = page.getByRole('radiogroup', { name: 'Show tasks as' }).element();
  expect(group.getAttribute('aria-labelledby')).toBe(label.id);
  expect(group.hasAttribute('aria-label')).toBe(false);
  expect(label.getBoundingClientRect().bottom).toBeLessThanOrEqual(group.getBoundingClientRect().top);
});

test('an icon goes before the label and is hidden from screen readers', async () => {
  await render(<SegmentedControl label="View" items={[{ id: 'list', label: 'List', icon: 'tasks' }, { id: 'board', label: 'Board' }]} defaultSelectedKey="list" />);
  const list = page.getByRole('radio', { name: 'List' }).element();
  const icon = list.querySelector('.a-icon')!;
  expect(icon.getAttribute('aria-hidden')).toBe('true');
  expect(icon.getBoundingClientRect().right).toBeLessThanOrEqual(list.querySelector('.a-segmented-control-segment-label')!.getBoundingClientRect().left);
});

test('a disabled control is dimmed and ignores clicks', async () => {
  const onSelectionChange = vi.fn();
  await render(<SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" isDisabled onSelectionChange={onSelectionChange} />);
  expect(getComputedStyle(document.querySelector('.a-segmented-control-group')!).opacity).toBe('0.4');
  await userEvent.click(page.getByRole('radio', { name: 'Month' }), { force: true });
  expect(onSelectionChange).not.toHaveBeenCalled();
});

test('in compact each segment is 44 high', async () => {
  await page.viewport(390, 844);
  await render(<SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" />);
  expect(document.querySelector('.a-segmented-control-segment')!.getBoundingClientRect().height).toBe(44);
});

test('under forced colors the track is outlined and the selected segment highlighted', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" />);
  expect(getComputedStyle(document.querySelector('.a-segmented-control-group')!).outlineStyle).toBe('solid');
  const day = page.getByRole('radio', { name: 'Day' }).element();
  expect(getComputedStyle(day).backgroundColor).toBe(resolve('Highlight', 'background-color'));
  await emulateMedia({ 'forced-colors': 'none' });
});

test('axe finds no violations', async () => {
  const view = await render(
    <>
      <SegmentedControl label="Range" items={ranges} defaultSelectedKey="week" />
      <SegmentedControl label="Show tasks as" isLabelVisible items={ranges} defaultSelectedKey="day" />
      <SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" isDisabled />
    </>,
  );
  await expectNoAxeViolations(view.container);
});
