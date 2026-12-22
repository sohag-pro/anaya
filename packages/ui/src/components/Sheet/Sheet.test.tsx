import { useContext, useEffect, useState, type ReactNode } from 'react';
import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { Button } from '../Button/Button';
import { Sheet, SheetPopoverContext, sheetOptions, type SheetSize } from './Sheet';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const modalHost = () => find('[data-anaya-overlay="modal"]');
const frame = () => new Promise((resolveFrame) => requestAnimationFrame(() => requestAnimationFrame(resolveFrame)));

function Harness({
  size,
  children,
  onChange,
  inShell = true,
  footer,
}: {
  size?: SheetSize;
  children?: ReactNode;
  onChange?: (open: boolean) => void;
  inShell?: boolean;
  footer?: ReactNode;
}) {
  const [isOpen, setOpen] = useState(false);
  const sheet = (
    <>
      <Button onPress={() => setOpen(true)}>Open</Button>
      <Sheet
        isOpen={isOpen}
        onOpenChange={(open) => {
          onChange?.(open);
          setOpen(open);
        }}
        size={size}
        title="Plan"
        footer={footer}
      >
        {children ?? <Button>First</Button>}
      </Sheet>
    </>
  );
  return inShell ? <AppShell>{sheet}</AppShell> : sheet;
}

async function open(): Promise<void> {
  await userEvent.click(page.getByRole('button', { name: 'Open' }));
  await vi.waitFor(() => expect(document.querySelector('.a-sheet')).not.toBeNull());
  await frame();
}

test('the option list holds the sizes', () => {
  expect(sheetOptions).toEqual({ size: ['sm', 'md', 'lg'] });
});

test('an open sheet mounts in the modal host and closing empties it', async () => {
  await page.viewport(1280, 800);
  await render(<Harness footer={<Button>Done</Button>} />);
  expect(modalHost().querySelector('.a-sheet')).toBeNull();
  await open();
  expect(modalHost().querySelector('.a-sheet')).not.toBeNull();
  const title = find('h2.a-sheet-title');
  expect(title.textContent).toBe('Plan');
  expect(find('[role="dialog"]').getAttribute('aria-labelledby')).toBe(title.id);
  expect(find('.a-sheet-footer').textContent).toBe('Done');
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(modalHost().querySelector('.a-sheet')).toBeNull());
});

test('outside a shell the sheet portals into the body', async () => {
  await render(<Harness inShell={false} />);
  await open();
  expect(find('.a-sheet').closest('[data-anaya-overlay]')).toBeNull();
  expect(document.body.contains(find('.a-sheet'))).toBe(true);
});

test('focus moves into the dialog, Tab cycles inside, and closing returns focus to the opener', async () => {
  await page.viewport(1280, 800);
  await render(
    <Harness>
      <Button>First</Button>
      <Button>Second</Button>
    </Harness>,
  );
  const opener = page.getByRole('button', { name: 'Open' }).element() as HTMLElement;
  await userEvent.click(page.getByRole('button', { name: 'Open' }));
  await vi.waitFor(() => expect(find('[role="dialog"]').contains(document.activeElement)).toBe(true));
  const dialog = find('[role="dialog"]');
  for (let i = 0; i < 6; i++) {
    await userEvent.tab();
    expect(dialog.contains(document.activeElement), `Tab ${i + 1} stays inside`).toBe(true);
  }
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(document.activeElement).toBe(opener));
});

test('on regular a click on the scrim dismisses and a click on the sheet does not', async () => {
  await page.viewport(1280, 800);
  const onChange = vi.fn();
  await render(<Harness onChange={onChange} />);
  await open();
  await userEvent.click(page.elementLocator(find('.a-sheet-title')));
  expect(onChange).not.toHaveBeenCalled();
  await userEvent.click(page.elementLocator(find('.a-sheet-scrim')), { position: { x: 8, y: 8 } });
  await vi.waitFor(() => expect(onChange).toHaveBeenCalledWith(false));
});

test('on regular the sheet is centred, 520 wide for md, and narrower or wider for sm and lg', async () => {
  await page.viewport(1280, 800);
  await render(<Harness />);
  await open();
  const rect = find('.a-sheet').getBoundingClientRect();
  expect(rect.width).toBe(520);
  expect(Math.round(rect.left + rect.width / 2)).toBe(640);
  expect(Math.round(rect.top + rect.height / 2)).toBe(400);
  expect(getComputedStyle(find('.a-sheet')).borderTopLeftRadius).toBe(resolve('var(--radius-sheet)', 'border-top-left-radius'));
  expect(getComputedStyle(find('.a-sheet')).borderBottomLeftRadius).toBe(resolve('var(--radius-sheet)', 'border-top-left-radius'));
});

test.each([
  ['sm', 400],
  ['lg', 720],
] as const)('size %s is %ipx wide on regular', async (size, width) => {
  await page.viewport(1280, 800);
  await render(<Harness size={size} />);
  await open();
  expect(find('.a-sheet').getBoundingClientRect().width).toBe(width);
});

test('on compact the sheet is pinned to the bottom with rounded top corners only', async () => {
  await page.viewport(390, 844);
  await render(<Harness />);
  await open();
  const sheet = find('.a-sheet');
  const style = getComputedStyle(sheet);
  const radius = resolve('var(--radius-sheet)', 'border-top-left-radius');
  expect(radius).toBe('26px');
  expect(style.insetBlockEnd).toBe('0px');
  expect(style.borderRadius).toBe('26px 26px 0px 0px');
  const rect = sheet.getBoundingClientRect();
  expect(rect.bottom).toBe(844);
  expect(rect.width).toBe(390);
});

test('on compact a click on the scrim above the sheet dismisses, a click on the drag handle does not', async () => {
  await page.viewport(390, 844);
  const onChange = vi.fn();
  await render(<Harness onChange={onChange} />);
  await open();
  const handle = find('.a-sheet-drag-handle');
  expect(handle.getAttribute('aria-hidden')).toBe('true');
  await userEvent.click(page.elementLocator(handle));
  expect(onChange).not.toHaveBeenCalled();
  await userEvent.click(page.elementLocator(find('.a-sheet-scrim')), { position: { x: 20, y: 20 } });
  await vi.waitFor(() => expect(onChange).toHaveBeenCalledWith(false));
});

test('a long sheet scrolls its body under a title that stays put', async () => {
  await page.viewport(1280, 600);
  await render(
    <Harness footer={<Button>Done</Button>}>
      {Array.from({ length: 60 }, (_, i) => (
        <p key={i}>Plan line {i}</p>
      ))}
    </Harness>,
  );
  await open();
  const sheet = find('.a-sheet');
  const body = find('.a-sheet-body');
  expect(sheet.getBoundingClientRect().height).toBeLessThanOrEqual(540);
  expect(body.scrollHeight).toBeGreaterThan(body.clientHeight);
  expect(getComputedStyle(body).overflowY).toBe('auto');
  const before = find('.a-sheet-title').getBoundingClientRect().top;
  const footerBefore = find('.a-sheet-footer').getBoundingClientRect().top;
  body.scrollTop = 200;
  expect(find('.a-sheet-title').getBoundingClientRect().top).toBe(before);
  expect(find('.a-sheet-footer').getBoundingClientRect().top).toBe(footerBefore);
});

test('the sheet provides its own popover host, inside the dialog, for a menu opened within it', async () => {
  await page.viewport(1280, 800);
  const seen: (HTMLElement | null)[] = [];
  function Probe() {
    const host = useContext(SheetPopoverContext);
    useEffect(() => {
      seen.push(host);
    }, [host]);
    return null;
  }
  await render(
    <Harness>
      <Probe />
    </Harness>,
  );
  await open();
  await vi.waitFor(() => expect(seen.at(-1)).toBe(find('[data-anaya-sheet-popover-host]')));
  expect(find('[role="dialog"]').contains(seen.at(-1) ?? null)).toBe(true);
  expect(getComputedStyle(seen.at(-1)!).position).toBe('fixed');
});

test('axe finds nothing in an open sheet', async () => {
  await page.viewport(1280, 800);
  await render(<Harness footer={<Button>Done</Button>} />);
  await open();
  await expectNoAxeViolations(find('[role="dialog"]'));
});
