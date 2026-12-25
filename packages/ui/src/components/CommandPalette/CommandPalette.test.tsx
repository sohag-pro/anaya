import { useState } from 'react';
import { afterEach, expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve, setScheme } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { Button } from '../Button/Button';
import { CommandPalette, filterCommandGroups, type CommandGroup, type CommandPaletteProps } from './CommandPalette';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const groups: CommandGroup[] = [
  {
    id: 'go',
    label: 'Go to',
    items: [
      { id: 'go-overview', label: 'Overview', icon: 'overview', hue: 'blue', keywords: ['home'] },
      { id: 'go-tasks', label: 'Tasks', icon: 'tasks', hue: 'orange', detail: '3 due today' },
      { id: 'go-money', label: 'Money', icon: 'money', hue: 'green', detail: 'Budget and spending' },
    ],
  },
  {
    id: 'create',
    label: 'Create',
    items: [
      { id: 'new-task', label: 'New task', icon: 'plus' },
      { id: 'new-note', label: 'New note', icon: 'notes', shortcut: '⌥N' },
    ],
  },
];

const labels = () => [...document.querySelectorAll('.a-command-palette-item-label')].map((el) => el.textContent);
const headers = () => [...document.querySelectorAll('.a-command-palette-header')].map((el) => el.textContent);
const input = () => find('.a-command-palette-input') as HTMLInputElement;
const focusedLabel = () => document.querySelector('.a-command-palette-item[data-focused] .a-command-palette-item-label')?.textContent;

function Harness(props: Partial<CommandPaletteProps> & { inShell?: boolean }) {
  const { inShell = true, ...rest } = props;
  const [isOpen, setOpen] = useState(false);
  const palette = (
    <>
      <Button onPress={() => setOpen(true)}>Open</Button>
      <CommandPalette
        groups={groups}
        onAction={() => undefined}
        {...rest}
        isOpen={isOpen}
        onOpenChange={(open) => {
          rest.onOpenChange?.(open);
          setOpen(open);
        }}
      />
    </>
  );
  return inShell ? <AppShell>{palette}</AppShell> : palette;
}

async function open(): Promise<void> {
  await userEvent.click(page.getByRole('button', { name: 'Open' }));
  await vi.waitFor(() => expect(document.activeElement).toBe(input()));
  // Measure after the enter animation, which slides the palette in.
  await Promise.all(find('.a-command-palette').getAnimations().map((animation) => animation.finished));
}

afterEach(() => setScheme('light'));

test('it opens in the shell popover host with focus in the search field and every group shown', async () => {
  await page.viewport(1280, 800);
  await render(<Harness />);
  await open();
  expect(find('[data-anaya-overlay="popover"]').contains(find('.a-command-palette'))).toBe(true);
  expect(find('[role="dialog"]').getAttribute('aria-label')).toBe('Command palette');
  expect(input().placeholder).toBe('Search or jump to…');
  expect(headers()).toEqual(['Go to', 'Create']);
  expect(labels()).toEqual(['Overview', 'Tasks', 'Money', 'New task', 'New note']);
  expect(find('.a-command-palette').dataset.material).toBe('thick');
  expect(document.querySelectorAll('.a-command-palette-item .a-symbol')).toHaveLength(3);
  expect(find('.a-command-palette-item-shortcut').textContent).toBe('⌥N');
});

test('outside a shell it portals into the body', async () => {
  await render(<Harness inShell={false} />);
  await open();
  expect(find('.a-command-palette').closest('[data-anaya-overlay]')).toBeNull();
});

test('filtering is case-insensitive over label, detail and keywords, and hides empty groups', async () => {
  await page.viewport(1280, 800);
  await render(<Harness />);
  await open();
  await userEvent.keyboard('NEW');
  expect(labels()).toEqual(['New task', 'New note']);
  expect(headers()).toEqual(['Create']);
  await userEvent.clear(input());
  await userEvent.keyboard('budget');
  expect(labels()).toEqual(['Money']);
  await userEvent.clear(input());
  await userEvent.keyboard('HOME');
  expect(labels()).toEqual(['Overview']);
});

test('no match shows the empty text', async () => {
  await render(<Harness emptyText="Nothing here" />);
  await open();
  await userEvent.keyboard('zzz');
  expect(labels()).toEqual([]);
  expect(find('.a-command-palette-empty').textContent).toBe('Nothing here');
});

test('arrow keys move, Enter runs the item and closes the palette', async () => {
  await page.viewport(1280, 800);
  const onAction = vi.fn();
  const onOpenChange = vi.fn();
  await render(<Harness onAction={onAction} onOpenChange={onOpenChange} />);
  await open();
  await userEvent.keyboard('{ArrowDown}');
  expect(focusedLabel()).toBe('Overview');
  await userEvent.keyboard('{ArrowDown}{ArrowDown}');
  expect(focusedLabel()).toBe('Money');
  expect(document.activeElement).toBe(input());
  await userEvent.keyboard('{Enter}');
  expect(onAction).toHaveBeenCalledWith('go-money');
  expect(onOpenChange).toHaveBeenLastCalledWith(false);
  await vi.waitFor(() => expect(document.querySelector('.a-command-palette')).toBeNull());
});

test('a click runs the item', async () => {
  await page.viewport(1280, 800);
  const onAction = vi.fn();
  await render(<Harness onAction={onAction} />);
  await open();
  await userEvent.click(page.getByText('New note'));
  expect(onAction).toHaveBeenCalledWith('new-note');
  await vi.waitFor(() => expect(document.querySelector('.a-command-palette')).toBeNull());
});

test('Escape clears the text first, then closes, and the query resets on reopen', async () => {
  await page.viewport(1280, 800);
  const onOpenChange = vi.fn();
  await render(<Harness onOpenChange={onOpenChange} />);
  await open();
  await userEvent.keyboard('tas');
  expect(labels()).toEqual(['Tasks', 'New task']);
  await userEvent.keyboard('{Escape}');
  expect(input().value).toBe('');
  expect(labels()).toHaveLength(5);
  expect(onOpenChange).not.toHaveBeenCalled();
  await userEvent.keyboard('{Escape}');
  expect(onOpenChange).toHaveBeenLastCalledWith(false);
  await vi.waitFor(() => expect(document.querySelector('.a-command-palette')).toBeNull());

  await open();
  await userEvent.keyboard('tas');
  await userEvent.click(page.elementLocator(find('.a-command-palette-scrim')), { position: { x: 8, y: 780 } });
  await vi.waitFor(() => expect(document.querySelector('.a-command-palette')).toBeNull());
  await open();
  expect(input().value).toBe('');
  expect(labels()).toHaveLength(5);
});

test('onInputChange reports the text, and groups the app adds while typing are shown as given', async () => {
  await page.viewport(1280, 800);
  const onInputChange = vi.fn();
  function Live() {
    const [results, setResults] = useState<CommandGroup[]>([]);
    return (
      <Harness
        groups={[...groups, ...results]}
        onInputChange={(text) => {
          onInputChange(text);
          setResults(text === '' ? [] : [{ id: 'server', label: 'Notes', items: [{ id: 'note-7', label: 'Garden plan', detail: 'Edited Monday' }] }]);
        }}
      />
    );
  }
  await render(<Live />);
  await open();
  await userEvent.keyboard('tas');
  expect(onInputChange).toHaveBeenLastCalledWith('tas');
  // 'Garden plan' does not contain 'tas', but it came from the app, so it is not filtered.
  expect(labels()).toEqual(['Tasks', 'New task', 'Garden plan']);
  expect(headers()).toEqual(['Go to', 'Create', 'Notes']);
  await userEvent.keyboard('{Escape}{Escape}');
  expect(onInputChange).toHaveBeenLastCalledWith('');
});

test('filterCommandGroups keeps app groups whole and drops empty ones', () => {
  const contains = (text: string, query: string) => text.toLowerCase().includes(query.toLowerCase());
  const own = new Set(['go', 'create']);
  const server: CommandGroup = { id: 'server', label: 'Found', items: [{ id: 'x', label: 'Elsewhere' }] };
  expect(filterCommandGroups([...groups, server], 'money', own, contains).map((g) => g.id)).toEqual(['go', 'server']);
  expect(filterCommandGroups([{ id: 'go', label: 'Go', items: [] }], '', own, contains)).toEqual([]);
});

test('on regular the palette is centred near the top and as wide as its token', async () => {
  await page.viewport(1280, 800);
  await render(<Harness />);
  await open();
  const rect = find('.a-command-palette').getBoundingClientRect();
  expect(rect.width).toBe(640);
  expect(Math.round(rect.left + rect.width / 2)).toBe(640);
  expect(Math.round(rect.top)).toBe(96);
  expect(getComputedStyle(find('.a-command-palette')).borderTopLeftRadius).toBe(resolve('var(--radius-sheet)', 'border-top-left-radius'));
  expect(getComputedStyle(find('[data-anaya-overlay="popover"]')).zIndex).toBe(resolve('var(--z-overlay)', 'z-index'));
  expect(find('.a-command-palette-item').getBoundingClientRect().height).toBe(32);
});

test('on compact the palette spans the screen near the top with 44px rows', async () => {
  await page.viewport(390, 844);
  await render(<Harness />);
  await open();
  const rect = find('.a-command-palette').getBoundingClientRect();
  expect(rect.width).toBe(390 - 16);
  expect(rect.left).toBe(8);
  expect(rect.top).toBe(8);
  for (const row of document.querySelectorAll('.a-command-palette-item')) expect(row.getBoundingClientRect().height).toBe(44);
});

test('reduced motion drops the slide', async () => {
  await emulateMedia({ 'prefers-reduced-motion': 'reduce' });
  expect(resolve('var(--command-palette-enter-offset)', 'inline-size')).toBe('0px');
  await emulateMedia({ 'prefers-reduced-motion': 'no-preference' });
  expect(resolve('var(--command-palette-enter-offset)', 'margin-top')).toBe('-8px');
});

test.each(['light', 'dark'] as const)('axe finds nothing in an open palette, %s', async (scheme) => {
  await page.viewport(1280, 800);
  setScheme(scheme);
  await render(<Harness />);
  await open();
  await userEvent.keyboard('{ArrowDown}');
  await expectNoAxeViolations(find('[role="dialog"]'));
  await userEvent.keyboard('zzz');
  await expectNoAxeViolations(find('[role="dialog"]'));
});
