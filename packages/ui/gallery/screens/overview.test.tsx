import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { countBlurredSurfaces, expectBlurWithinBudget } from '../../test/blur-budget';
import { needsYouItems } from '../content/overview';
import { expectCompositionOnly } from '../patterns/source-scan';
import { screens } from '../screens';
import overview from './overview';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './overview.tsx?raw';

const all = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => [...root.querySelectorAll<T>(selector)];
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');
const section = (title: string) => all('.a-section').find((el) => el.querySelector('h2')!.textContent === title)!;

async function renderCompact() {
  await page.viewport(390, 844);
  return render(overview.render('compact'));
}

test('the gallery lists the Overview and no test file', () => {
  expect(screens.map((screen) => screen.name)).toEqual(['Overview']);
});

test('regular: the sidebar marks Overview as the current page', async () => {
  await render(overview.render('regular'));
  const current = all('.a-sidebar [aria-current="page"]');
  expect(current.map((el) => el.querySelector('.a-sidebar-item-label')!.textContent)).toEqual(['Overview']);
  expect(all('.a-sidebar-item')).toHaveLength(18);
  expect(all('.a-tab-bar')).toHaveLength(0);
});

test('regular: the toolbar has a search field, a primary New button and a glass More button', async () => {
  await render(overview.render('regular'));
  const toolbar = document.querySelector('.a-toolbar')!;
  expect(toolbar.querySelector('.a-search-field input')!.getAttribute('placeholder')).toBe('Search');
  const buttons = all('.a-button', toolbar);
  expect(buttons.map((el) => [el.getAttribute('data-variant'), el.getAttribute('aria-label') ?? el.textContent])).toEqual([
    ['primary', 'New'],
    ['glass', 'More'],
  ]);
});

test('the page header greets on Monday, 8 December', async () => {
  await render(overview.render('regular'));
  expect(document.querySelector('h1')!.textContent).toBe('Good evening');
  expect(document.querySelector('.a-page-header-subtitle')!.textContent).toBe('Monday, 8 December');
});

test('the sections stack in order with the round-1 content', async () => {
  await render(overview.render('regular'));
  expect(all('.a-section h2').map((el) => el.textContent)).toEqual([
    'Needs you', 'Missions', 'Claude usage', 'Home', 'Today', 'Money', 'Security', 'Recent',
  ]);
  expect(all('.a-card h3', section('Needs you'))).toHaveLength(3);
  expect(all('.a-list-item', section('Missions'))).toHaveLength(3);
  expect(all('.a-progress-ring', section('Claude usage'))).toHaveLength(3);
  expect(all('.a-tile', section('Home'))).toHaveLength(6);
  expect(all('.a-check-circle', section('Today'))).toHaveLength(4);
  expect(section('Money').textContent).toContain('৳18,240');
  expect(section('Security').textContent).toContain('2 critical vulnerabilities in acme/web');
  expect(section('Security').textContent).toContain('lodash, next');
  expect(section('Security').textContent).toContain('No leaked secrets in 6 pull requests this week');
  expect(all('.a-timeline-event', section('Recent'))).toHaveLength(4);
  expect(all('.a-carousel')).toHaveLength(0);
});

test('compact: tab bar, carousel, two columns of Home tiles and no sidebar', async () => {
  await renderCompact();
  expect(all('.a-sidebar')).toHaveLength(0);
  expect(document.querySelector<HTMLElement>('.a-tab-bar')!.getBoundingClientRect().height).toBeGreaterThan(0);
  expect(all('.a-tab').map((el) => el.querySelector('.a-tab-label')!.textContent)).toEqual(['Overview', 'Inbox', 'Missions', 'Assistant', 'More']);
  expect(all('.a-carousel[aria-label="Needs you"] .a-card')).toHaveLength(3);
  const columns = new Set(all('.a-tile', section('Home')).map((el) => Math.round(el.getBoundingClientRect().x)));
  expect(columns.size).toBe(2);
  const scroller = document.querySelector('.a-app-shell-scroll')!;
  expect(scroller.scrollWidth).toBe(scroller.clientWidth);
});

test('the compact screen keeps its shell when the window is wide', async () => {
  await render(overview.render('compact'));
  expect(document.querySelector('.a-app-shell')!.getAttribute('data-density')).toBe('compact');
  expect(all('.a-sidebar')).toHaveLength(0);
  expect(all('.a-tab-bar')).toHaveLength(1);
});

test('Review plan opens the sheet, moves focus into it, and Escape closes it', async () => {
  await render(overview.render('regular'));
  const opener = page.getByRole('button', { name: 'Review plan' });
  await userEvent.click(opener);
  await vi.waitFor(() => expect(dialog()?.contains(document.activeElement)).toBe(true));
  expect(dialog()!.querySelector('h2')!.textContent).toBe('Plan for Add CSV export to invoices');
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(dialog()).toBeNull());
  await vi.waitFor(() => expect(document.activeElement).toBe(opener.element()));
});

test('the sheet shows the plan of the item that opened it, also while it closes', async () => {
  // Only one round-1 item has a plan, so the second is given one for this test.
  const second = needsYouItems[1]!;
  const original = { ...second };
  Object.assign(second, { subject: 'Rate-limit the public API', actions: { primary: 'Review plan' } });
  try {
    await render(overview.render('regular'));
    await userEvent.click(page.getByRole('button', { name: 'Review plan' }).nth(1));
    await vi.waitFor(() => expect(dialog()?.querySelector('h2')!.textContent).toBe('Plan for Rate-limit the public API'));
    // The sheet has no exit animation yet. A long one holds it in its exiting state, so its content can be read.
    const style = document.head.appendChild(document.createElement('style'));
    style.dataset.test = '';
    style.textContent = '@keyframes test-exit { to { opacity: 0 } } .a-sheet-scrim[data-exiting] { animation: test-exit 60s }';
    await userEvent.keyboard('{Escape}');
    await vi.waitFor(() => expect(document.querySelector('.a-sheet-scrim[data-exiting]')).not.toBeNull());
    expect(dialog()!.querySelector('h2')!.textContent).toBe('Plan for Rate-limit the public API');
  } finally {
    delete second.subject;
    Object.assign(second, original);
  }
});

test.each(['Cancel', 'Ask for changes', 'Approve and start'])('the sheet button "%s" closes it', async (name) => {
  await render(overview.render('regular'));
  await userEvent.click(page.getByRole('button', { name: 'Review plan' }));
  await userEvent.click(page.getByRole('button', { name }));
  await vi.waitFor(() => expect(dialog()).toBeNull());
});

test('compact: the sheet rises from the bottom', async () => {
  await renderCompact();
  await userEvent.click(page.getByRole('button', { name: 'Review plan' }));
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(document.querySelector('.a-sheet-scrim')!.getAttribute('data-density')).toBe('compact');
  await vi.waitFor(() => expect(Math.round(document.querySelector('.a-sheet')!.getBoundingClientRect().bottom)).toBe(844));
});

test.each(['regular', 'compact'] as const)('%s: at most 16 blurred surfaces', async (viewport) => {
  if (viewport === 'compact') await page.viewport(390, 844);
  await render(overview.render(viewport));
  expect(countBlurredSurfaces(document.documentElement)).toBeGreaterThan(0);
  expectBlurWithinBudget(document.documentElement);
});

test.each(['regular', 'compact'] as const)('%s: at most 16 blurred surfaces with the plan sheet open', async (viewport) => {
  if (viewport === 'compact') await page.viewport(390, 844);
  await render(overview.render(viewport));
  const closed = countBlurredSurfaces(document.documentElement);
  await userEvent.click(page.getByRole('button', { name: 'Review plan' }));
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  // The sheet and its scrim blur too. The sheet is portalled to the body, so count the whole document.
  expect(countBlurredSurfaces(document.documentElement)).toBeGreaterThan(closed);
  // Sheet open sits at exactly 16/16 today: no headroom. Any new glass surface trips this gate.
  // R21 in .superpowers/sdd/2026-12-22-shell-and-overview/progress.md has the rationale.
  expectBlurWithinBudget(document.documentElement);
});

test('regular passes axe at 1280', async () => {
  const view = await render(overview.render('regular'));
  await expectNoAxeViolations(view.container);
});

test('compact passes axe at 390', async () => {
  const view = await renderCompact();
  await expectNoAxeViolations(view.container);
});

test('the Overview only composes @anaya/ui and the patterns', () => {
  expectCompositionOnly(source);
});
