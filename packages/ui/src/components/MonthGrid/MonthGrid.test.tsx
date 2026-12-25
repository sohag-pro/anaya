import { CalendarDate } from '@internationalized/date';
import { afterEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { axeOverAxes, expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Card } from '../Card/Card';
import { MonthGrid, type MonthGridProps } from './MonthGrid';
import { sampleMarks, sampleToday } from './MonthGrid.gallery';

function find<T extends HTMLElement = HTMLElement>(selector: string, root: ParentNode = document): T {
  const el = root.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const cells = () => [...document.querySelectorAll<HTMLElement>('.a-month-grid-cell')];
const cellFor = (day: number) => cells().find((cell) => !cell.hasAttribute('data-outside-month') && cell.textContent?.startsWith(String(day)))!;
const december = (props: Partial<MonthGridProps> = {}) => (
  <Card>
    <MonthGrid label="Calendar" marks={sampleMarks} today={sampleToday} {...props} />
  </Card>
);

afterEach(async () => {
  await emulateMedia({ 'forced-colors': 'none' });
});

test('it shows the month of today, named in the header, with seven weekday columns', async () => {
  await render(december());
  expect(find('.a-month-grid-heading').textContent).toBe('December 2026');
  expect(document.querySelectorAll('.a-month-grid-weekday')).toHaveLength(7);
  expect(cells().length % 7).toBe(0);
  expect(cells().filter((cell) => !cell.hasAttribute('data-outside-month'))).toHaveLength(31);
});

test('the grid is a labelled grid, and each day is named by its date plus its mark label', async () => {
  await render(december());
  const grid = find('[role="grid"]');
  expect(grid.getAttribute('aria-label')).toContain('Calendar');
  const busy = cellFor(18);
  expect(busy.getAttribute('aria-label')).toContain('December 18, 2026');
  const description = document.getElementById(busy.getAttribute('aria-describedby')!)!;
  expect(description.textContent).toBe('2 deadlines, 1 task, 1 event');
  // Read by screen readers, but it takes no room
  const box = description.getBoundingClientRect();
  expect(box.width * box.height).toBe(0);
  expect(cellFor(3).hasAttribute('aria-describedby')).toBe(false);
});

test('a day draws one dot per tone, three at most, in the tone marks', async () => {
  await render(december());
  const dots = (day: number) => [...cellFor(day).querySelectorAll<HTMLElement>('.a-month-grid-mark')];
  expect(dots(3)).toHaveLength(0);
  expect(dots(9).map((dot) => dot.dataset.tone)).toEqual(['neutral', 'info']);
  expect(dots(18).map((dot) => dot.dataset.tone)).toEqual(['critical', 'critical', 'neutral']);
  expect(getComputedStyle(dots(4)[0]!).backgroundColor).toBe(resolve('var(--tone-critical-mark)', 'background-color'));
  expect(find('.a-month-grid-marks', cellFor(9)).getAttribute('aria-hidden')).toBe('true');
});

test('days outside the month are muted, take no focus and draw no marks', async () => {
  await render(december());
  const outside = cells().filter((cell) => cell.hasAttribute('data-outside-month'));
  expect(outside.length).toBeGreaterThan(0);
  const january = outside.find((cell) => cell.textContent?.startsWith('1') && cell.getAttribute('aria-label')?.includes('January'))!;
  expect(january.querySelectorAll('.a-month-grid-mark')).toHaveLength(0);
  expect(january.getAttribute('aria-disabled')).toBe('true');
  expect(getComputedStyle(find('.a-month-grid-day', january)).color).toBe(resolve('var(--text-tertiary)', 'color'));
});

test('the today prop rings its day in the accent and the selected day fills with it', async () => {
  await render(december({ defaultValue: new CalendarDate(2026, 12, 18) }));
  const today = cellFor(25);
  expect(today.hasAttribute('data-current')).toBe(true);
  const ring = getComputedStyle(find('.a-month-grid-day', today));
  expect(ring.outlineStyle).toBe('solid');
  expect(ring.outlineColor).toBe(resolve('var(--accent-ink)', 'color'));
  expect(ring.color).toBe(resolve('var(--accent-ink)', 'color'));
  const selected = cellFor(18);
  expect(selected.hasAttribute('data-selected')).toBe(true);
  const fill = getComputedStyle(find('.a-month-grid-day', selected));
  expect(fill.backgroundColor).toBe(resolve('var(--accent-solid)', 'background-color'));
  expect(fill.color).toBe(resolve('var(--accent-on)', 'color'));
  expect(getComputedStyle(find('.a-month-grid-day', cellFor(19))).outlineStyle).toBe('none');
});

test('weekends are drawn like any other day', async () => {
  await render(december());
  // 26 December 2026 is a Saturday and 27 a Sunday
  const colors = [24, 26, 27].map((day) => getComputedStyle(find('.a-month-grid-day', cellFor(day))).color);
  expect(new Set(colors).size).toBe(1);
});

test('pressing a day selects it; the arrows move the month; Today comes back and selects today', async () => {
  const onChange = vi.fn();
  const onFocusChange = vi.fn();
  const view = await render(december({ onChange, onFocusChange }));
  await userEvent.click(cellFor(9));
  expect(onChange).toHaveBeenLastCalledWith(new CalendarDate(2026, 12, 9));
  await view.getByRole('button', { name: 'Next month' }).click();
  await vi.waitFor(() => expect(find('.a-month-grid-heading').textContent).toBe('January 2027'));
  await view.getByRole('button', { name: 'Previous month' }).click();
  await view.getByRole('button', { name: 'Previous month' }).click();
  await vi.waitFor(() => expect(find('.a-month-grid-heading').textContent).toBe('November 2026'));
  await view.getByRole('button', { name: 'Today', exact: true }).click();
  await vi.waitFor(() => expect(find('.a-month-grid-heading').textContent).toBe('December 2026'));
  expect(onChange).toHaveBeenLastCalledWith(sampleToday);
  expect(onFocusChange).toHaveBeenLastCalledWith(sampleToday);
});

test('a controlled focused date sets the month on screen', async () => {
  await render(december({ focusedDate: new CalendarDate(2027, 3, 10) }));
  expect(find('.a-month-grid-heading').textContent).toBe('March 2027');
});

test('the arrow keys walk the days and cross into the next month, with a visible focus ring', async () => {
  const onFocusChange = vi.fn();
  await render(december({ onFocusChange, defaultFocusedDate: new CalendarDate(2026, 12, 31) }));
  cellFor(31).focus();
  await userEvent.keyboard('{ArrowRight}');
  expect(onFocusChange).toHaveBeenLastCalledWith(new CalendarDate(2027, 1, 1));
  await vi.waitFor(() => expect(find('.a-month-grid-heading').textContent).toBe('January 2027'));
  const focused = document.activeElement as HTMLElement;
  expect(focused.classList.contains('a-month-grid-cell')).toBe(true);
  await userEvent.keyboard('{ArrowDown}');
  await vi.waitFor(() => expect((document.activeElement as HTMLElement).hasAttribute('data-focus-visible')).toBe(true));
  expect(getComputedStyle(document.activeElement!).outlineStyle).not.toBe('none');
  await userEvent.keyboard('{Enter}');
  expect(document.activeElement!.getAttribute('aria-selected') ?? (document.activeElement as HTMLElement).dataset.selected).toBeTruthy();
});

test('on a phone the grid fits 390 px and every day is at least 44 px tall', async () => {
  await page.viewport(390, 844);
  const view = await render(december());
  for (const cell of cells()) expect(cell.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
  const grid = find('.a-month-grid-grid').getBoundingClientRect();
  const root = find('.a-month-grid').getBoundingClientRect();
  expect(grid.width).toBeCloseTo(root.width, 0);
  expect(view.container.scrollWidth).toBeLessThanOrEqual(view.container.clientWidth);
  const widths = cells().map((cell) => Math.round(cell.getBoundingClientRect().width));
  expect(new Set(widths).size).toBeLessThanOrEqual(2);
  await page.viewport(1280, 800);
});

test('in a right-to-left page the arrows are mirrored', async () => {
  await render(<div dir="rtl">{december()}</div>);
  for (const icon of document.querySelectorAll('.a-month-grid-header .a-icon')) expect(getComputedStyle(icon).scale).toBe('-1 1');
});

test('forced colors keep the selection, the today ring and the marks visible', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(december({ defaultValue: new CalendarDate(2026, 12, 18) }));
  expect(getComputedStyle(find('.a-month-grid-day', cellFor(18))).backgroundColor).toBe(resolve('Highlight', 'background-color'));
  expect(getComputedStyle(find('.a-month-grid-day', cellFor(25))).outlineColor).toBe(resolve('CanvasText', 'color'));
  expect(getComputedStyle(find('.a-month-grid-mark', cellFor(4))).backgroundColor).toBe(resolve('CanvasText', 'background-color'));
});

test('axe finds no violations in light and dark, with reduce transparency and increase contrast, at both sizes', async () => {
  const count = await axeOverAxes({ name: 'MonthGrid' }, async (mount) => {
    const view = await mount(december({ defaultValue: new CalendarDate(2026, 12, 18) }));
    await expectNoAxeViolations(view.container);
  });
  expect(count).toBe(16);
});
