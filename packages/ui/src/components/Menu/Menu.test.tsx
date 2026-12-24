import { useState } from 'react';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { AppShell } from '../AppShell/AppShell';
import { Button } from '../Button/Button';
import { Sheet } from '../Sheet/Sheet';
import { Menu, MenuItem } from './Menu';
import { MenuTrigger } from './MenuTrigger';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const frame = () => new Promise((resolveFrame) => requestAnimationFrame(() => requestAnimationFrame(resolveFrame)));
const focusedLabel = () => document.activeElement?.textContent ?? '';

function Fixture({ onDelete = () => undefined, inShell = true }: { onDelete?: () => void; inShell?: boolean }) {
  const tree = (
    <MenuTrigger>
      <Button id="more">Actions</Button>
      <Menu labelledBy="more">
        <MenuItem id="rename" label="Rename" icon="notes" shortcut="⌘R" onAction={() => undefined} />
        <MenuItem id="share" label="Share" onAction={() => undefined} />
        <MenuItem id="settings" label="Settings" onAction={() => undefined} />
        <MenuItem id="delete" label="Delete" destructive onAction={onDelete} />
      </Menu>
    </MenuTrigger>
  );
  return inShell ? <AppShell>{tree}</AppShell> : tree;
}

async function openMenu(): Promise<void> {
  await userEvent.click(page.getByRole('button', { name: 'Actions' }));
  await vi.waitFor(() => expect(document.querySelector('[role="menu"]')).not.toBeNull());
  await frame();
}

test('a click opens the menu inside the shell popover host', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  expect(find('[data-anaya-overlay="popover"]').contains(find('.a-menu'))).toBe(true);
  expect(find('.a-menu').getAttribute('data-material')).toBe('thick');
  expect(find('[role="menu"]').getAttribute('aria-labelledby')).toBe('more');
});

test('without a shell the menu portals into the body', async () => {
  await render(<Fixture inShell={false} />);
  await openMenu();
  expect(document.body.contains(find('.a-menu'))).toBe(true);
  expect(document.querySelector('[data-anaya-overlay="popover"]')).toBeNull();
});

test('ArrowDown walks the items and wraps at the end', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  await userEvent.keyboard('{ArrowDown}');
  const first = focusedLabel();
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{ArrowDown}');
  expect(focusedLabel()).toContain('Delete');
  await userEvent.keyboard('{ArrowDown}');
  expect(focusedLabel()).toBe(first);
});

test('a typed S jumps to the next item starting with S, in either case', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  await userEvent.keyboard('{ArrowDown}');
  await userEvent.keyboard('s');
  expect(focusedLabel()).toContain('Share');
  await vi.waitFor(async () => {
    await userEvent.keyboard('S');
    expect(focusedLabel()).toContain('Settings');
  });
});

test('Escape closes the menu and returns focus to the trigger', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(document.querySelector('[role="menu"]')).toBeNull());
  // React Aria restores focus in an animation frame after the menu unmounts.
  await expect.poll(() => document.activeElement).toBe(page.getByRole('button', { name: 'Actions' }).element());
});

test('a plain item runs onAction and closes the menu', async () => {
  await page.viewport(1280, 800);
  const spy = vi.fn();
  await render(
    <AppShell>
      <MenuTrigger>
        <Button>Actions</Button>
        <Menu>
          <MenuItem id="a" label="Alpha" onAction={spy} />
        </Menu>
      </MenuTrigger>
    </AppShell>,
  );
  await openMenu();
  await userEvent.keyboard('{ArrowDown}{Enter}');
  expect(spy).toHaveBeenCalledTimes(1);
  await vi.waitFor(() => expect(document.querySelector('[role="menu"]')).toBeNull());
});

test('a destructive item asks for a second Enter, and Escape backs out of the ask', async () => {
  await page.viewport(1280, 800);
  const spy = vi.fn();
  await render(<Fixture onDelete={spy} />);
  await openMenu();
  await userEvent.keyboard('d');
  const item = () => find('[data-destructive]');
  await userEvent.keyboard('{Enter}');
  expect(spy).not.toHaveBeenCalled();
  expect(item().hasAttribute('data-pending-confirm')).toBe(true);
  expect(item().textContent).toContain('Press again to confirm');
  expect(document.querySelector('[role="menu"]')).not.toBeNull();

  await userEvent.keyboard('{Escape}');
  expect(item().hasAttribute('data-pending-confirm')).toBe(false);
  expect(item().textContent).toContain('Delete');
  expect(document.querySelector('[role="menu"]')).not.toBeNull();

  await userEvent.keyboard('{Enter}{Enter}');
  expect(spy).toHaveBeenCalledTimes(1);
  await vi.waitFor(() => expect(document.querySelector('[role="menu"]')).toBeNull());
});

test('the confirm prompt is announced through a polite live region and cleared on cancel', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  await userEvent.keyboard('d');
  const live = () => find('[data-destructive] [aria-live="polite"]');
  expect(live().getAttribute('aria-atomic')).toBe('true');
  expect(live().textContent).toBe('');
  await userEvent.keyboard('{Enter}');
  expect(live().textContent).toBe('Press again to confirm');
  await userEvent.keyboard('{Escape}');
  expect(live().textContent).toBe('');
});

test('moving to another item drops the pending confirm', async () => {
  await page.viewport(1280, 800);
  const spy = vi.fn();
  await render(<Fixture onDelete={spy} />);
  await openMenu();
  await userEvent.keyboard('d{Enter}');
  expect(find('[data-destructive]').hasAttribute('data-pending-confirm')).toBe(true);
  await userEvent.keyboard('{ArrowUp}');
  expect(find('[data-destructive]').hasAttribute('data-pending-confirm')).toBe(false);
  expect(spy).not.toHaveBeenCalled();
});

test('the destructive label reads the critical ink and the shortcut reads the secondary text colour', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  const probe = (token: string) => {
    const el = document.createElement('span');
    el.style.color = `var(${token})`;
    document.body.append(el);
    const value = getComputedStyle(el).color;
    el.remove();
    return value;
  };
  expect(getComputedStyle(find('[data-destructive]')).color).toBe(probe('--tone-critical-ink'));
  const shortcut = find('kbd.a-menu-item-shortcut');
  expect(shortcut.textContent).toBe('⌘R');
  expect(getComputedStyle(shortcut).color).toBe(probe('--text-secondary'));
  expect(getComputedStyle(find('.a-menu')).minWidth).toBe('220px');
});

test('a menu opened inside a sheet renders in the sheet, not the shell popover host', async () => {
  await page.viewport(1280, 800);
  function InSheet() {
    const [open, setOpen] = useState(false);
    return (
      <AppShell>
        <Button onPress={() => setOpen(true)}>Open</Button>
        <Sheet isOpen={open} onOpenChange={setOpen} title="Plan">
          <MenuTrigger>
            <Button>Actions</Button>
            <Menu>
              <MenuItem id="a" label="Alpha" onAction={() => undefined} />
            </Menu>
          </MenuTrigger>
        </Sheet>
      </AppShell>
    );
  }
  await render(<InSheet />);
  await userEvent.click(page.getByRole('button', { name: 'Open' }));
  await vi.waitFor(() => expect(document.querySelector('.a-sheet')).not.toBeNull());
  await frame();
  await userEvent.click(page.getByRole('button', { name: 'Actions' }));
  await vi.waitFor(() => expect(document.querySelector('.a-menu')).not.toBeNull());
  const menu = find('.a-menu');
  expect(find('.a-sheet').contains(menu)).toBe(true);
  expect(find('[data-anaya-sheet-popover-host]').contains(menu)).toBe(true);
  expect(find('[data-anaya-overlay="popover"]').contains(menu)).toBe(false);
});

test('axe finds nothing in an open menu', async () => {
  await page.viewport(1280, 800);
  await render(<Fixture />);
  await openMenu();
  await expectNoAxeViolations(find('.a-menu'));
});
