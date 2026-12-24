import { useEffect } from 'react';
import { expect, test, vi } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { stubVisualViewport } from '../../../test/probe-visualviewport';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { createLiveRegion } from '../../live-region';
import { AppShell, appShellOptions } from './AppShell';
import { useShell, useShellOptional, type ShellContext } from './shell-context';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const frame = () => new Promise((resolveFrame) => requestAnimationFrame(() => requestAnimationFrame(resolveFrame)));

const RendersNothing = () => null;

const shell = (
  <AppShell sidebar={<div data-side>Side</div>} toolbar={<div data-tool>Top</div>} tabBar={<div data-tabs>Tabs</div>}>
    Hello
  </AppShell>
);

test('the option list holds the densities', () => {
  expect(appShellOptions).toEqual({ density: ['regular', 'compact'] });
});

test('at 1280 by 800 the shell is regular: a sidebar panel on the left, the toolbar at the inline end', async () => {
  await render(shell);
  const root = find('div.a-app-shell');
  expect(root.dataset.density).toBe('regular');
  const side = find('.a-app-shell-sidebar').getBoundingClientRect();
  expect(side.width).toBe(216);
  expect(side.left).toBe(8);
  expect(side.top).toBe(8);
  expect(side.bottom).toBe(800 - 8);
  expect(getComputedStyle(find('.a-app-shell-sidebar')).borderTopLeftRadius).toBe(resolve('var(--radius-panel)', 'border-top-left-radius'));
  const tool = find('.a-app-shell-toolbar').getBoundingClientRect();
  expect(tool.right).toBe(1280 - 8);
  expect(tool.top).toBe(8);
  expect(find('.a-app-shell-tab-bar')).toBeDefined();
  expect(getComputedStyle(find('.a-app-shell-tab-bar')).display).toBe('none');
});

test('the overlay hosts exist with the right attributes and let clicks through', async () => {
  await render(shell);
  const popover = find('[data-anaya-overlay="popover"]');
  const modal = find('[data-anaya-overlay="modal"]');
  expect(popover.parentElement).toBe(find('.a-app-shell'));
  expect(modal.parentElement).toBe(find('.a-app-shell'));
  expect(popover.compareDocumentPosition(find('.a-app-shell-content')) & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy();
  expect(popover.compareDocumentPosition(modal) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  for (const host of [popover, modal]) {
    const style = getComputedStyle(host);
    expect(style.position).toBe('fixed');
    expect(style.pointerEvents).toBe('none');
  }
  expect(getComputedStyle(popover).zIndex).toBe('200');
  expect(getComputedStyle(modal).zIndex).toBe('300');
});

test('at 390 by 844 the shell is compact: no sidebar in the accessibility tree, the tab bar pinned bottom', async () => {
  await page.viewport(390, 844);
  await render(shell);
  expect(find('div.a-app-shell').dataset.density).toBe('compact');
  expect(getComputedStyle(find('.a-app-shell-sidebar')).display).toBe('none');
  // display: none takes the sidebar out of the accessibility tree.
  expect(find('[data-side]').checkVisibility()).toBe(false);
  expect(find('[data-tabs]').checkVisibility()).toBe(true);
  const tabs = find('.a-app-shell-tab-bar').getBoundingClientRect();
  expect(tabs.bottom).toBe(844 - 12);
  expect(find('.a-app-shell-content').getBoundingClientRect().left).toBe(0);
});

test('at compact a sidebar that renders nothing leaves the toolbar at the inline end and the tab bar full width', async () => {
  // The app passes its Sidebar at every size, and the Sidebar renders nothing on compact.
  await page.viewport(390, 844);
  await render(
    <AppShell sidebar={<RendersNothing />} toolbar={<div data-tool>Top</div>} tabBar={<div data-tabs>Tabs</div>}>
      Hello
    </AppShell>,
  );
  expect(find('.a-app-shell-toolbar').getBoundingClientRect().right).toBe(390 - 12);
  expect(find('.a-app-shell-tab-bar').getBoundingClientRect().width).toBe(390 - 24);
});

test('between 700 and 1099 the shell is medium and keeps the sidebar', async () => {
  await page.viewport(900, 700);
  await render(shell);
  expect(find('div.a-app-shell').dataset.density).toBe('medium');
  expect(getComputedStyle(find('.a-app-shell-sidebar')).display).not.toBe('none');
  expect(getComputedStyle(find('.a-app-shell-tab-bar')).display).toBe('none');
});

test('the density follows a resize', async () => {
  await render(shell);
  expect(find('div.a-app-shell').dataset.density).toBe('regular');
  await page.viewport(390, 844);
  await vi.waitFor(() => expect(find('div.a-app-shell').dataset.density).toBe('compact'));
});

test('a forced density wins over the viewport', async () => {
  await render(<AppShell density="compact" sidebar={<div>Side</div>} tabBar={<div>Tabs</div>}>Hello</AppShell>);
  expect(find('div.a-app-shell').dataset.density).toBe('compact');
  expect(getComputedStyle(find('.a-app-shell-sidebar')).display).toBe('none');
  expect(getComputedStyle(find('.a-app-shell-tab-bar')).display).not.toBe('none');
});

test('useShell throws outside a shell', async () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
  function Probe() {
    useShell();
    return null;
  }
  try {
    await expect(render(<Probe />)).rejects.toThrow(/AppShell/);
  } finally {
    spy.mockRestore();
  }
});

test('useShell inside a shell returns the overlays, the density, the scroll root and announce', async () => {
  let seen: ShellContext | undefined;
  function Probe() {
    const shell = useShell();
    useEffect(() => {
      seen = shell;
    });
    return null;
  }
  await render(<AppShell><Probe /></AppShell>);
  await vi.waitFor(() => expect(seen?.overlayModal).not.toBeNull());
  expect(seen?.densityComputed).toBe('regular');
  expect(seen?.overlayPopover).toBe(find('[data-anaya-overlay="popover"]'));
  expect(seen?.overlayModal).toBe(find('[data-anaya-overlay="modal"]'));
  expect(seen?.scrollRoot).toBe(find('.a-app-shell-scroll'));
  expect(typeof seen?.live).toBe('function');
});

test('announce writes to one polite, atomic region inside the shell', async () => {
  let announce: ShellContext['live'] | undefined;
  function Probe() {
    const { live } = useShell();
    useEffect(() => {
      announce = live;
    });
    return null;
  }
  await render(<AppShell><Probe /></AppShell>);
  const region = find('.a-app-shell [aria-live="polite"][aria-atomic="true"]');
  await vi.waitFor(() => announce?.('Sync finished', 'sync'));
  expect(region.textContent).toBe('Sync finished');
  expect(document.querySelectorAll('[aria-live]')).toHaveLength(1);
});

test('the live region throttles per source and replaces the text in place', async () => {
  const root = document.createElement('div');
  root.style.setProperty('--live-throttle', '80ms');
  document.body.append(root);
  const region = createLiveRegion(root);
  const host = root.querySelector('[aria-live="polite"]')!;
  try {
    region.announce('one', 'a');
    expect(host.textContent).toBe('one');
    region.announce('two', 'a');
    region.announce('three', 'a');
    expect(host.textContent).toBe('one');
    region.announce('other', 'b');
    expect(host.textContent).toBe('other');
    await vi.waitFor(() => expect(host.textContent).toBe('three'), { timeout: 500 });
    expect(host.children).toHaveLength(0);
  } finally {
    region.destroy();
    root.remove();
  }
  expect(root.querySelector('[aria-live]')).toBeNull();
});

test('the live region reads its window from --live-throttle, ten seconds by default', async () => {
  expect(resolve('var(--live-throttle)', 'transition-duration')).toBe('10s');
  vi.useFakeTimers();
  const root = document.createElement('div');
  document.body.append(root);
  const region = createLiveRegion(root);
  const host = root.querySelector('[aria-live]')!;
  try {
    region.announce('first');
    region.announce('second');
    await vi.advanceTimersByTimeAsync(9_000);
    expect(host.textContent).toBe('first');
    await vi.advanceTimersByTimeAsync(1_100);
    expect(host.textContent).toBe('second');
  } finally {
    region.destroy();
    root.remove();
    vi.useRealTimers();
  }
});

test('Review Focus 1: content scrolls under the toolbar and publishes its scroll position', async () => {
  await render(
    <AppShell toolbar={<div data-tool>Top</div>}>
      <div style={{ blockSize: '1200px' }}>Tall</div>
    </AppShell>,
  );
  const scroller = find('.a-app-shell-scroll');
  const root = find('.a-app-shell');
  expect(scroller.getBoundingClientRect().top).toBe(0);
  expect(scroller.getBoundingClientRect().height).toBe(800);
  const tool = find('.a-app-shell-toolbar');
  expect(Number(getComputedStyle(tool).zIndex)).toBeGreaterThan(Number(getComputedStyle(scroller).zIndex));
  scroller.scrollTo(0, 50);
  await frame();
  expect(scroller.scrollTop).toBe(50);
  expect(root.style.getPropertyValue('--scroll-top')).toBe('50');
  expect(root.style.getPropertyValue('--scroll-height')).toBe(String(scroller.scrollHeight));
  scroller.scrollTo(0, 0);
  await frame();
  expect(root.style.getPropertyValue('--scroll-top')).toBe('0');
});

test('two shells in one render report an error', async () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
  try {
    await render(
      <>
        <AppShell>One</AppShell>
        <AppShell>Two</AppShell>
      </>,
    );
    expect(spy.mock.calls.some(([message]) => String(message).includes('more than one AppShell'))).toBe(true);
  } finally {
    spy.mockRestore();
  }
});

test('one shell reports no error', async () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
  try {
    await render(<AppShell>One</AppShell>);
    expect(spy).not.toHaveBeenCalled();
  } finally {
    spy.mockRestore();
  }
});

test('Review Focus 2: an open keyboard lifts the tab bar above it, and closing it drops the bar back', async () => {
  await page.viewport(390, 844);
  await render(shell);
  const tabs = find('.a-app-shell-tab-bar');
  expect(tabs.getBoundingClientRect().bottom).toBe(844 - 12);
  const restore = stubVisualViewport(300);
  await frame();
  expect(tabs.getBoundingClientRect().bottom).toBe(844 - 300 - 12);
  restore();
  await frame();
  expect(tabs.getBoundingClientRect().bottom).toBe(844 - 12);
});

test('the shell paints the backdrop and passes axe', async () => {
  function Mount() {
    useEffect(() => {}, []);
    return null;
  }
  const view = await render(
    <AppShell sidebar={<nav aria-label="Main">Side</nav>} toolbar={<div>Top</div>} tabBar={<div>Tabs</div>}>
      <Mount />
      <h1>Overview</h1>
    </AppShell>,
  );
  expect(getComputedStyle(find('.a-app-shell')).backgroundImage).toContain('radial-gradient');
  await expectNoAxeViolations(view.container);
});

test('useShellOptional returns null outside a shell and the context inside one', async () => {
  const seen: (ShellContext | null)[] = [];
  function Probe() {
    seen.push(useShellOptional());
    return null;
  }
  await render(<Probe />);
  expect(seen.at(-1)).toBeNull();
  await render(<AppShell><Probe /></AppShell>);
  await vi.waitFor(() => expect(seen.at(-1)).not.toBeNull());
  expect(seen.at(-1)?.densityComputed).toBe('regular');
});

test('an announcement made in a child mount effect is not lost', async () => {
  function Child() {
    const { live } = useShell();
    useEffect(() => live('Loaded', 'child'), [live]);
    return null;
  }
  await render(<AppShell><Child /></AppShell>);
  await vi.waitFor(() => expect(find('[aria-live="polite"]').textContent).toBe('Loaded'));
});
