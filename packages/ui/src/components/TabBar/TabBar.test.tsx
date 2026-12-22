import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { stubVisualViewport } from '../../../test/probe-visualviewport';
import { resolve } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { TabBar } from './TabBar';
import { Tab } from './Tab';
import { Badge } from '../Badge/Badge';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

const badge = <Badge label="unread">3</Badge>;

function bar(currentItemId = 'overview') {
  return (
    <TabBar
      currentItemId={currentItemId}
      items={
        <>
          <Tab id="overview" icon="overview" label="Overview" href="#overview" />
          <Tab id="inbox" icon="inbox" label="Inbox" href="#inbox" badge={badge} />
          <Tab id="missions" icon="missions" label="Missions" href="#missions" />
          <Tab id="assistant" icon="assistant" label="Assistant" href="#assistant" />
          <Tab id="more" icon="ellipsis" label="More" href="#more" />
        </>
      }
    />
  );
}

const shell = <AppShell tabBar={bar()}>Page</AppShell>;

test('at 390 by 844 the tab bar is a clear glass capsule 56px tall, pinned to the bottom', async () => {
  await page.viewport(390, 844);
  await render(shell);
  const el = find('nav.a-tab-bar');
  expect(el.classList.contains('a-surface')).toBe(true);
  expect(el.dataset.material).toBe('clear');
  expect(el.getAttribute('aria-label')).toBe('Main');
  const box = el.getBoundingClientRect();
  expect(box.height).toBe(56);
  expect(box.bottom).toBe(844 - 12);
  expect(getComputedStyle(el).borderTopLeftRadius).toBe(resolve('var(--radius-sheet)', 'border-top-left-radius'));
  expect(getComputedStyle(el).paddingBottom).toBe('6px');
});

test('five tabs render, each at least 44 by 44, and the bar is not rendered outside compact', async () => {
  await page.viewport(390, 844);
  const view = await render(shell);
  const tabs = document.querySelectorAll<HTMLElement>('a.a-tab');
  expect([...tabs].map((t) => t.querySelector('.a-tab-label')!.textContent)).toEqual(['Overview', 'Inbox', 'Missions', 'Assistant', 'More']);
  for (const tab of tabs) {
    const box = tab.getBoundingClientRect();
    expect(box.width).toBeGreaterThanOrEqual(44);
    expect(box.height).toBeGreaterThanOrEqual(44);
  }
  await view.unmount();
  await page.viewport(1280, 800);
  await render(shell);
  expect(document.querySelector('nav.a-tab-bar')).toBeNull();
});

test('a tab stacks the icon above the label, with the badge at the icon top-right', async () => {
  await page.viewport(390, 844);
  await render(shell);
  const tab = find('a[href="#inbox"]');
  const icon = tab.querySelector('.a-icon')!.getBoundingClientRect();
  const label = tab.querySelector('.a-tab-label')!.getBoundingClientRect();
  expect(label.top).toBeGreaterThanOrEqual(icon.bottom - 0.5);
  const b = find('.a-badge').getBoundingClientRect();
  expect(b.left + b.width / 2).toBeGreaterThan(icon.left + icon.width / 2);
  expect(b.top + b.height / 2).toBeLessThan(icon.top + icon.height / 2);
});

test('the current tab is marked and inked in the accent; others use secondary text', async () => {
  await page.viewport(390, 844);
  await render(<AppShell tabBar={bar('missions')}>Page</AppShell>);
  const current = document.querySelectorAll('a.a-tab[aria-current="page"]');
  expect(current).toHaveLength(1);
  expect(current[0]!.getAttribute('href')).toBe('#missions');
  expect(getComputedStyle(current[0]!).color).toBe(resolve('var(--accent-ink)', 'color'));
  expect(getComputedStyle(find('a[href="#inbox"]')).color).toBe(resolve('var(--text-secondary)', 'color'));
});

test('keyboard focus on a tab draws the ring', async () => {
  await page.viewport(390, 844);
  await render(shell);
  await userEvent.tab();
  const el = find('a[href="#overview"]');
  expect(document.activeElement).toBe(el);
  const style = getComputedStyle(el);
  expect(style.outlineStyle).toBe('solid');
  expect(style.outlineColor).toBe(resolve('var(--accent-ink)', 'color'));
  expect(style.outlineOffset).toBe('2px');
});

test('Review Focus 2: with the keyboard open the bar sits above it, and it returns when the keyboard closes', async () => {
  await page.viewport(390, 844);
  await render(shell);
  const el = find('nav.a-tab-bar');
  expect(el.getBoundingClientRect().bottom).toBe(844 - 12);
  const restore = stubVisualViewport(300);
  await frame();
  expect(el.getBoundingClientRect().bottom).toBe(844 - 300 - 12);
  expect(el.getBoundingClientRect().height).toBe(56);
  restore();
  await frame();
  expect(el.getBoundingClientRect().bottom).toBe(844 - 12);
});

test('the bar adds no visualViewport listener of its own', async () => {
  await page.viewport(390, 844);
  const restore = stubVisualViewport(0);
  const viewport = window.visualViewport!;
  const added: string[] = [];
  const original = viewport.addEventListener.bind(viewport);
  viewport.addEventListener = ((type: string, ...rest: unknown[]) => {
    added.push(type);
    return (original as (...args: unknown[]) => void)(type, ...rest);
  }) as typeof viewport.addEventListener;
  try {
    await render(<TabBar currentItemId="overview" items={<Tab id="overview" icon="overview" label="Overview" href="#overview" />} />);
    expect(added).toEqual([]);
  } finally {
    restore();
  }
});

test('the tab bar and its tabs pass axe', async () => {
  await page.viewport(390, 844);
  const view = await render(shell);
  await expectNoAxeViolations(view.container);
});

test('the badge count is hidden from screen readers and its text equivalent is not glued to the label', async () => {
  await page.viewport(390, 844);
  await render(shell);
  const tab = find('a[href="#inbox"]');
  expect(tab.querySelector('.a-badge [aria-hidden="true"]')!.textContent).toBe('3');
  await expect.element(page.getByRole('link', { name: /^Inbox\b/ })).toBeInTheDocument();
  await expect.element(page.getByRole('link', { name: 'Inbox 3 unread', exact: true })).toBeInTheDocument();
});
