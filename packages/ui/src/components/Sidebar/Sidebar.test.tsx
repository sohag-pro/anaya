import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { applySettings } from '../../settings';
import { AppShell } from '../AppShell/AppShell';
import { Button } from '../Button/Button';
import { Sidebar } from './Sidebar';
import { SidebarGroup } from './SidebarGroup';
import { SidebarItem } from './SidebarItem';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

// The Logo component is not built yet, and Badge arrives with Task 18: both are plain stand-ins here.
const brand = (
  <>
    <span data-logo>Anaya</span>
    <Button variant="glass" size="lg" icon="sidebar" label="Hide sidebar" />
  </>
);
const badge = <span data-badge>3</span>;

function full(currentItemId = 'overview', label = 'Tasks') {
  return (
    <Sidebar
      brand={brand}
      currentItemId={currentItemId}
      items={
        <>
          <SidebarGroup>
            <SidebarItem id="overview" icon="overview" label="Overview" href="#overview" />
            <SidebarItem id="tasks" icon="tasks" label={label} href="#tasks" badge={badge} />
          </SidebarGroup>
          <SidebarGroup label="Engineering">
            <SidebarItem id="reviews" icon="reviews" label="Reviews" href="#reviews" />
          </SidebarGroup>
        </>
      }
    />
  );
}

function largestText() {
  applySettings({
    appearance: 'light',
    accent: 'blue',
    textSize: 'largest',
    reduceTransparency: false,
    increaseContrast: false,
    reduceMotion: false,
  });
}

test('the sidebar is a clear glass panel, 216 wide with the panel radius', async () => {
  await page.viewport(1280, 800);
  await render(full());
  const el = find('nav.a-sidebar');
  expect(el.classList.contains('a-surface')).toBe(true);
  expect(el.dataset.material).toBe('clear');
  expect(el.getAttribute('aria-label')).toBe('Main');
  const style = getComputedStyle(el);
  expect(style.borderTopLeftRadius).toBe('18px');
  expect(el.getBoundingClientRect().width).toBe(216);
  expect(Sidebar.options).toEqual({});
});

test('inside the shell the panel sits 8px from the edges and fills the height', async () => {
  await page.viewport(1280, 800);
  await render(<AppShell sidebar={full()}>Page</AppShell>);
  const box = find('nav.a-sidebar').getBoundingClientRect();
  expect([box.left, box.top, box.width, box.bottom]).toEqual([8, 8, 216, 792]);
});

test('an item is a 32px link with the row radius and a 24px hit area', async () => {
  await page.viewport(1280, 800);
  await render(full());
  const el = find('a.a-sidebar-item');
  const box = el.getBoundingClientRect();
  expect(box.height).toBe(32);
  expect(box.width).toBeGreaterThanOrEqual(24);
  expect(getComputedStyle(el).borderTopLeftRadius).toBe(resolve('var(--radius-row)', 'border-top-left-radius'));
  expect(el.getAttribute('href')).toBe('#overview');
  expect(el.querySelector('.a-icon')).not.toBeNull();
});

test('keyboard focus on an item draws the ring', async () => {
  await render(full());
  await userEvent.tab(); // the toggle
  await userEvent.tab();
  const el = find('a.a-sidebar-item');
  expect(document.activeElement).toBe(el);
  const style = getComputedStyle(el);
  expect(style.outlineStyle).toBe('solid');
  expect(style.outlineColor).toBe(resolve('var(--accent-ink)', 'color'));
  expect(style.outlineOffset).toBe('2px');
});

test('the current item is marked, filled and inked in the accent', async () => {
  await render(full('overview'));
  const items = document.querySelectorAll<HTMLElement>('a.a-sidebar-item');
  const current = [...items].filter((el) => el.getAttribute('aria-current') === 'page');
  expect(current).toHaveLength(1);
  const style = getComputedStyle(current[0]!);
  expect(current[0]!.textContent).toBe('Overview');
  expect(style.backgroundColor).toBe(resolve('var(--selection-fill)', 'background-color'));
  expect(style.color).toBe(resolve('var(--accent-ink)', 'color'));
  const other = getComputedStyle(find('a[href="#tasks"]'));
  expect(other.backgroundColor).toBe('rgba(0, 0, 0, 0)');
  expect(other.color).toBe(resolve('var(--text-primary)', 'color'));
});

test('the first group has no header; the second has a footnote label after one separator', async () => {
  await render(full());
  const groups = document.querySelectorAll<HTMLElement>('.a-sidebar-group');
  expect(groups).toHaveLength(2);
  expect(groups[0]!.querySelector('.a-sidebar-group-label')).toBeNull();
  expect(groups[0]!.querySelector('.a-sidebar-separator')).toBeNull();
  const label = groups[1]!.querySelector<HTMLElement>('.a-sidebar-group-label')!;
  expect(label.textContent).toBe('Engineering');
  expect(label.querySelector<HTMLElement>('.a-text')!.dataset.variant).toBe('footnote');
  expect(getComputedStyle(label).color).toBe(resolve('var(--text-secondary)', 'color'));
  expect(document.querySelectorAll('.a-sidebar-separator')).toHaveLength(1);
  expect(groups[1]!.querySelector('.a-sidebar-separator')!.nextElementSibling).toBe(label);
  expect(page.getByRole('list', { name: 'Engineering' }).elements()).toHaveLength(1);
});

test('a labelled group that comes first hides its separator', async () => {
  await render(
    <Sidebar
      brand={brand}
      currentItemId="a"
      items={
        <SidebarGroup label="Only">
          <SidebarItem id="a" icon="home" label="A" href="#a" />
        </SidebarGroup>
      }
    />,
  );
  expect(getComputedStyle(find('.a-sidebar-separator')).display).toBe('none');
});

test('a badge is pinned to the inline end of the row', async () => {
  await render(full());
  const row = find('a[href="#tasks"]').getBoundingClientRect();
  const badgeBox = find('[data-badge]').getBoundingClientRect();
  expect(row.right - badgeBox.right).toBeLessThanOrEqual(8 + 0.5);
  expect(badgeBox.left).toBeGreaterThan(find('a[href="#tasks"] .a-sidebar-item-label').getBoundingClientRect().left);
});

test('a trailing node follows the badge', async () => {
  await render(
    <Sidebar
      brand={brand}
      currentItemId="a"
      items={
        <SidebarGroup>
          <SidebarItem id="a" icon="home" label="A" href="#a" badge={badge} trailing={<span data-trailing>x</span>} />
        </SidebarGroup>
      }
    />,
  );
  expect(find('[data-trailing]').getBoundingClientRect().left).toBeGreaterThan(find('[data-badge]').getBoundingClientRect().right - 1);
});

test('at the largest text size a 24-character label wraps in full and the row grows', async () => {
  largestText();
  await render(full('overview', 'Engineering reviews'));
  const el = find('a[href="#tasks"]');
  const label = find('a[href="#tasks"] .a-sidebar-item-label');
  expect(label.scrollHeight).toBeLessThanOrEqual(label.clientHeight);
  expect(label.getBoundingClientRect().height).toBeGreaterThan(parseFloat(getComputedStyle(label).lineHeight) * 1.5);
  expect(el.getBoundingClientRect().height).toBeGreaterThan(32);
});

test('a 120-character unbroken label keeps the panel width and is cut short', async () => {
  largestText();
  await render(full('overview', 'W'.repeat(120)));
  expect(find('nav.a-sidebar').getBoundingClientRect().width).toBe(216);
  const row = find('a[href="#tasks"]').getBoundingClientRect();
  const label = find('a[href="#tasks"] .a-sidebar-item-label');
  expect(label.scrollHeight).toBeGreaterThan(label.clientHeight);
  expect(label.getBoundingClientRect().right).toBeLessThanOrEqual(row.right);
  expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(document.documentElement.clientWidth);
});

test('the brand slot holds the logo and a 32 by 32 toggle', async () => {
  await page.viewport(1280, 800);
  await render(full());
  expect(find('.a-sidebar-brand [data-logo]')).toBeDefined();
  const toggle = find('.a-sidebar-brand button.a-button');
  expect(toggle.dataset.variant).toBe('glass');
  expect(toggle.getAttribute('aria-label')).toBe('Hide sidebar');
  expect(toggle.querySelector('.a-icon')).not.toBeNull();
  const box = toggle.getBoundingClientRect();
  expect([box.width, box.height]).toEqual([32, 32]);
});

test('compact shells render no sidebar', async () => {
  await render(
    <AppShell density="compact" sidebar={full()}>
      Page
    </AppShell>,
  );
  expect(document.querySelector('nav.a-sidebar')).toBeNull();
});

test('a medium shell floats the sidebar while it is open and drops it when closed', async () => {
  await page.viewport(900, 800);
  const { rerender } = await render(<AppShell sidebar={full()}>Page</AppShell>);
  const el = find('nav.a-sidebar');
  expect(el.hasAttribute('data-floating')).toBe(true);
  expect(getComputedStyle(el).position).toBe('absolute');
  const box = el.getBoundingClientRect();
  expect([box.left, box.top]).toEqual([8, 8]);
  await rerender(
    <AppShell
      sidebar={
        <Sidebar brand={brand} currentItemId="overview" items={null} isOpen={false} />
      }
    >
      Page
    </AppShell>,
  );
  expect(document.querySelector('nav.a-sidebar')).toBeNull();
});

test('an item outside a sidebar throws a clear error', async () => {
  const errors = console.error;
  console.error = () => {};
  try {
    await expect(render(<SidebarItem id="a" icon="home" label="A" href="#a" />)).rejects.toThrow(/needs a Sidebar/);
  } finally {
    console.error = errors;
  }
});

test('an empty sidebar and a full one pass axe', async () => {
  await render(<Sidebar brand={brand} currentItemId="" items={null} />);
  await expectNoAxeViolations(document.body);
});

test('a full sidebar passes axe', async () => {
  await render(full());
  await expectNoAxeViolations(document.body);
});
