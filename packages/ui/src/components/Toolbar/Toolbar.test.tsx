import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { Button } from '../Button/Button';
import { Sidebar } from '../Sidebar/Sidebar';
import { Toolbar } from './Toolbar';
import { ToolbarGroup } from './ToolbarGroup';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

// SearchField arrives with Task 11: a second plain button stands in for it.
const controls = (
  <>
    <Button variant="secondary" size="lg" icon="search" label="Search" />
    <Button variant="primary" size="lg" icon="plus">New</Button>
    <Button variant="glass" size="lg" icon="ellipsis" label="More" />
  </>
);

test('the toolbar is a clear glass capsule at least 32px tall', async () => {
  await page.viewport(1280, 800);
  await render(<Toolbar>{controls}</Toolbar>);
  const el = find('.a-toolbar');
  expect(el.classList.contains('a-surface')).toBe(true);
  expect(el.dataset.material).toBe('clear');
  expect(el.getAttribute('role')).toBe('toolbar');
  const style = getComputedStyle(el);
  expect(style.borderTopLeftRadius).toBe(resolve('var(--radius-control)', 'border-top-left-radius'));
  expect(el.getBoundingClientRect().height).toBeGreaterThanOrEqual(32);
  expect(Toolbar.options).toEqual({});
});

test('its controls are 32px tall with 8px between them', async () => {
  await page.viewport(1280, 800);
  await render(<Toolbar>{controls}</Toolbar>);
  const boxes = [...document.querySelectorAll<HTMLElement>('.a-toolbar button')].map((b) => b.getBoundingClientRect());
  expect(boxes).toHaveLength(3);
  for (const box of boxes) expect(box.height).toBe(32);
  expect(boxes[1]!.left - boxes[0]!.right).toBe(8);
  expect(boxes[2]!.left - boxes[1]!.right).toBe(8);
});

test('on a touch screen the controls grow and still do not overlap', async () => {
  await page.viewport(390, 800);
  await render(<Toolbar>{controls}</Toolbar>);
  const buttons = [...document.querySelectorAll<HTMLElement>('.a-toolbar button')];
  const boxes = buttons.map((b) => b.getBoundingClientRect());
  for (let i = 1; i < boxes.length; i += 1) expect(boxes[i]!.left).toBeGreaterThanOrEqual(boxes[i - 1]!.right);
  // The hit area is a pseudo-element: neighbours' reach stops at the gap.
  for (const b of buttons) {
    const hit = getComputedStyle(b, '::after');
    expect(hit.insetInlineStart === '' || parseFloat(hit.insetInlineStart) <= 0).toBe(true);
  }
});

test('two groups are parted by a hairline separator with a 10px gap after it', async () => {
  await page.viewport(1280, 800);
  await render(
    <Toolbar>
      <ToolbarGroup>
        <Button variant="glass" size="lg" icon="sidebar" label="Show sidebar" />
      </ToolbarGroup>
      <ToolbarGroup>
        <Button variant="primary" size="lg" icon="plus">New</Button>
      </ToolbarGroup>
    </Toolbar>,
  );
  const groups = document.querySelectorAll<HTMLElement>('.a-toolbar-group');
  expect(groups).toHaveLength(2);
  expect(getComputedStyle(groups[0]!).borderInlineStartWidth).toBe('0px');
  const second = getComputedStyle(groups[1]!);
  expect(second.borderInlineStartWidth).toBe('1px');
  expect(second.borderInlineStartColor).toBe(resolve('var(--separator)', 'color'));
  const line = groups[1]!.getBoundingClientRect().left;
  const next = groups[1]!.querySelector('button')!.getBoundingClientRect().left;
  expect(next - line - 1).toBe(10);
  const before = groups[0]!.getBoundingClientRect().right;
  expect(line - before).toBe(8);
});

test('closed at medium, the sidebar frees its column and the page padding', async () => {
  await page.viewport(900, 800);
  const brand = <span>Anaya</span>;
  const shell = (isOpen: boolean) => (
    <AppShell
      sidebar={<Sidebar brand={brand} currentItemId="" items={null} isOpen={isOpen} />}
      toolbar={<Toolbar>{controls}</Toolbar>}
    >
      Page
    </AppShell>
  );
  const { rerender } = await render(shell(true));
  expect(parseFloat(getComputedStyle(find('.a-app-shell-content')).paddingInlineStart)).toBe(8 + 216 + 8);
  await rerender(shell(false));
  expect(getComputedStyle(find('.a-app-shell-content')).paddingInlineStart).toBe('0px');
  const toolbar = find('.a-app-shell-toolbar').getBoundingClientRect();
  expect(toolbar.right).toBe(900 - 8);
  expect(getComputedStyle(find('.a-app-shell')).gridTemplateColumns).toBe('884px');
});

test('a toolbar with groups passes axe', async () => {
  await render(
    <Toolbar>
      <ToolbarGroup>
        <Button variant="glass" size="lg" icon="sidebar" label="Show sidebar" />
      </ToolbarGroup>
      <ToolbarGroup>{controls}</ToolbarGroup>
    </Toolbar>,
  );
  await expectNoAxeViolations(document.body);
});

test('the toolbar is one tab stop and the arrow keys move between its controls', async () => {
  await page.viewport(1280, 800);
  await render(
    <>
      <Toolbar>{controls}</Toolbar>
      <Button>After</Button>
    </>,
  );
  const [first, second, third] = [...document.querySelectorAll<HTMLElement>('.a-toolbar button')];
  await userEvent.tab();
  expect(document.activeElement).toBe(first);
  await userEvent.keyboard('{ArrowRight}');
  expect(document.activeElement).toBe(second);
  await userEvent.keyboard('{ArrowRight}');
  expect(document.activeElement).toBe(third);
  await userEvent.keyboard('{ArrowLeft}');
  expect(document.activeElement).toBe(second);
  await userEvent.tab();
  expect(document.activeElement).toBe(document.querySelector('.a-toolbar ~ button'));
});
