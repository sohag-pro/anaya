import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { combinations, comboKey, defineGallery, defineScreen, isScreenEntry } from '@anaya/ui/gallery';
import { App } from '../gallery/App';
import { ComponentPage } from '../gallery/ComponentPage';
import { allEntries, entries } from '../gallery/entries';
import { ScreenPage } from '../gallery/ScreenPage';
import { screens } from '../gallery/screens';
import { fixtureScreen } from './fixtures/screen';
import { readState, writeState, type GalleryState } from '../gallery/url';
import * as ui from '../src/index';
import { axeOverAxes, axesMatrix, describeAxes, expectNoAxeViolations, sizes } from './a11y';
import { emulateMedia, resolve } from './css';

// The real screens stay in, so each one is covered here as it lands.
vi.mock(import('../gallery/screens'), async (importOriginal) => ({
  screens: [...(await importOriginal()).screens, (await import('./fixtures/screen')).fixtureScreen],
}));

function kebab(name: string): string {
  return name.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
}

test('every component with options has exactly one gallery entry, using the same options object', () => {
  const withOptions = Object.entries(ui).filter(([, v]) => typeof v === 'function' && 'options' in v);
  expect(entries.map((e) => e.name).sort()).toEqual(withOptions.map(([k]) => k).sort());
  for (const e of entries) expect(e.options).toBe((ui as Record<string, { options?: unknown }>)[e.name]?.options);
});

test.each(entries.map((e) => [e.name, e] as const))('%s renders every combination', async (_name, entry) => {
  await render(<ComponentPage entry={entry} />);
  for (const combo of combinations(entry.options)) {
    // Scoped to the render wrapper, so the cell's own Stack and caption Text cannot satisfy it.
    const rendered = document.querySelector(`[data-gallery-combo="${comboKey(combo)}"] [data-gallery-render] .a-${kebab(entry.name)}`);
    expect(rendered, comboKey(combo)).not.toBeNull();
  }
});

test('the coverage query finds nothing when an entry renders nothing', async () => {
  const empty = defineGallery({ name: 'Text', options: { variant: ['body'] }, render: () => null });
  await render(<ComponentPage entry={empty} />);
  const cell = document.querySelector('[data-gallery-combo="variant=body"]');
  expect(cell).not.toBeNull();
  expect(cell?.querySelector('[data-gallery-render]')).not.toBeNull();
  expect(cell?.querySelector('[data-gallery-render] .a-text')).toBeNull();
  // The caption is a Text, so an unscoped query would have found it.
  expect(cell?.querySelector('.a-text')).not.toBeNull();
});

test('each extra renders inside a data-gallery-render wrapper', async () => {
  const withExtra = entries.find((e) => e.extras?.length);
  if (!withExtra) return;
  await render(<ComponentPage entry={withExtra} />);
  expect(document.querySelectorAll('h3 + [data-gallery-render]').length).toBe(withExtra.extras?.length);
});

test.each(entries.map((e) => [e.name, e] as const))('%s shows its markup and its extras under h3 labels', async (_name, entry) => {
  await render(<ComponentPage entry={entry} />);
  expect(document.querySelector('h2')?.textContent).toBe(entry.name);
  const code = document.querySelector('[data-gallery-combo] details code');
  expect(code?.textContent).toContain('a-');
  const labels = [...document.querySelectorAll('h3')].map((h) => h.textContent);
  expect(labels).toEqual((entry.extras ?? []).map((extra) => extra.label));
});

test('the settings matrix is every appearance, transparency, contrast and size combination', () => {
  const matrix = axesMatrix();
  expect(matrix).toHaveLength(16);
  expect(new Set(matrix.map(describeAxes)).size).toBe(16);
});

test.each(entries.map((e) => [e.name, e] as const))('%s has no axe violations in any appearance, transparency, contrast or size', async (_name, entry) => {
  const runs = await axeOverAxes(entry, async (renderPage) => {
    const view = await renderPage(<ComponentPage entry={entry} />);
    await expectNoAxeViolations(view.container);
  });
  expect(runs).toBe(16);
});

const glass = '.a-surface:is([data-material="clear"], [data-material="regular"], [data-material="thick"])';

/** Tinted and secondary buttons sit on glass, never straight on the backdrop (§7.2). Returns the names of those that do not. */
function offGlass(buttons: Element[]): string[] {
  return buttons
    .filter((button) => !button.parentElement?.closest(glass))
    .map((button) => button.textContent || button.getAttribute('aria-label') || '(no name)');
}

const buttonsByVariant = (variant: string) => [...document.querySelectorAll(`.a-button[data-variant="${variant}"]`)];

test.each(['tinted', 'secondary'] as const)('every %s button in the entries sits on glass', async (variant) => {
  let count = 0;
  for (const entry of entries) {
    const view = await render(<ComponentPage entry={entry} />);
    const buttons = buttonsByVariant(variant);
    count += buttons.length;
    expect(offGlass(buttons), entry.name).toEqual([]);
    await view.unmount();
  }
  expect(count).toBeGreaterThan(0);
});

test.each(['tinted', 'secondary'] as const)('every %s button in the gallery chrome sits on glass', async (variant) => {
  await render(<App />);
  const chrome = buttonsByVariant(variant).filter((button) => !button.closest('[data-gallery-render]'));
  if (variant === 'tinted') expect(chrome.length).toBeGreaterThan(0);
  expect(offGlass(chrome)).toEqual([]);
});

test('readState(writeState(s)) round-trips a non-default state', () => {
  const state: GalleryState = {
    component: 'Button',
    appearance: 'dark',
    accent: 'orange',
    textSize: 'largest',
    reduceTransparency: true,
    increaseContrast: true,
    reduceMotion: true,
    frame: 'compact',
    embed: true,
    screen: 'Fixture screen',
    viewport: 'compact',
  };
  expect(readState(writeState(state))).toEqual(state);
});

test('readState keeps every key present, and writeState drops the defaults', () => {
  const read = readState('?appearance=system&accent=blue');
  expect(Object.keys(read).sort()).toEqual(
    ['accent', 'appearance', 'component', 'embed', 'frame', 'increaseContrast', 'reduceMotion', 'reduceTransparency', 'screen', 'textSize', 'viewport'],
  );
  expect(writeState(read)).toBe('');
  for (const patch of [{ appearance: 'dark' }, { accent: 'orange' }, { textSize: 'largest' }, { reduceTransparency: true }, { increaseContrast: true }, { reduceMotion: true }, { frame: 'compact' }, { embed: true }, { screen: 'Fixture screen' }, { viewport: 'compact' }] as const) {
    const state = { ...readState(''), ...patch };
    expect(readState(writeState(state)), JSON.stringify(patch)).toEqual(state);
  }
});

test('defaults stay out of the query', () => {
  expect(writeState(readState(''))).toBe('');
  expect(readState('').component).toBe(entries[0]?.name);
});

test('pressing Dark sets the color-scheme meta and the query', async () => {
  await render(<App />);
  await userEvent.click(page.getByRole('button', { name: 'Dark', exact: true }));
  await expect.poll(() => document.querySelector('meta[name="color-scheme"]')?.getAttribute('content')).toBe('dark');
  expect(new URLSearchParams(location.search).get('appearance')).toBe('dark');
  expect(page.getByRole('button', { name: 'Dark', exact: true }).element().getAttribute('aria-pressed')).toBe('true');
});

test('compact renders a 390 wide iframe of the same state in embed mode', async () => {
  history.replaceState(null, '', '?frame=compact&component=Card');
  await render(<App />);
  const frame = document.querySelector('iframe');
  expect(frame?.title).toBe('Compact preview');
  expect(frame?.getBoundingClientRect().width).toBe(390);
  // The iframe's own border must not eat into the phone's viewport.
  await expect.poll(() => frame?.contentWindow?.innerWidth).toBe(390);
  const src = frame?.getAttribute('src') ?? '';
  expect(src).toContain('frame=regular');
  expect(src).toContain('embed=1');
  expect(src).toContain('component=Card');
});

test('embed renders only the component page', async () => {
  history.replaceState(null, '', '?embed=1');
  await render(<App />);
  expect(document.querySelector('h1')).toBeNull();
  expect(document.querySelector('h2')?.textContent).toBe(entries[0]?.name);
});

const overrides = [
  ['an outline: none override in a layer', '@layer components { .a-test-override { outline: none; } }'],
  ['an unlayered outline: none override', '.a-test-override { outline: none; }'],
  ['an unlayered dashed red override', '.a-test-override { outline: 4px dashed red; }'],
] as const;

test.each(
  (['Surface', 'Button'] as const).flatMap((name) => overrides.map(([label, css]) => [name, label, css] as const)),
)('forced colors keep the %s outline against %s', async (name, _label, css) => {
  await emulateMedia({ 'forced-colors': 'active' });
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = css;
  document.head.append(style);
  try {
    const view = await render(
      name === 'Surface' ? (
        <div className="a-surface a-test-override" data-material="regular">
          Content
        </div>
      ) : (
        <ui.Button>Approve</ui.Button>
      ),
    );
    const el = document.querySelector<HTMLElement>(name === 'Surface' ? '.a-surface' : '.a-button')!;
    el.classList.add('a-test-override');
    const computed = getComputedStyle(el);
    expect(computed.outlineStyle).toBe('solid');
    expect(computed.outlineWidth).toBe('1px');
    expect(computed.outlineColor).toBe(resolve('CanvasText', 'outline-color'));
    await view.unmount();
  } finally {
    style.remove();
  }
});

const screenCases = allEntries.filter(isScreenEntry).map((e) => [e.name, e] as const);

const shells = () => [...document.querySelectorAll('.a-app-shell')];

test('defineScreen makes a screen entry with its name and render function', () => {
  const render = () => null;
  expect(defineScreen({ name: 'Overview', render })).toEqual({ kind: 'screen', name: 'Overview', render });
});

test('isScreenEntry tells screens from component entries', () => {
  expect(isScreenEntry(defineScreen({ name: 'Overview', render: () => null }))).toBe(true);
  expect(isScreenEntry(defineGallery({ name: 'Text', options: {}, render: () => null }))).toBe(false);
});

test('allEntries holds the component entries, then the screens', () => {
  expect(allEntries).toEqual([...entries, ...screens]);
  expect(screens.length).toBeGreaterThan(0);
});

const navNames = () => [...document.querySelectorAll('nav')].map((nav) => nav.getAttribute('aria-label'));
const navButtons = (label: string) => [...document.querySelectorAll(`nav[aria-label="${label}"] button`)].map((b) => b.textContent);

test('the nav groups component entries, then screen entries', async () => {
  await render(<App />);
  expect(navNames()).toEqual(['Components', 'Screens']);
  expect(navButtons('Components')).toEqual(entries.map((e) => e.name));
  expect(navButtons('Screens')).toEqual(screens.map((e) => e.name));
});

test('with no screens the Screens group is left out', async () => {
  const removed = screens.splice(0);
  try {
    const view = await render(<App />);
    expect(navNames()).toEqual(['Components']);
    await view.unmount();
  } finally {
    screens.push(...removed);
  }
});

test.each(screenCases)('%s renders one app shell above a compact iframe', async (_name, entry) => {
  await render(<ScreenPage entry={entry} />);
  expect(shells()).toHaveLength(1);
  const frame = document.querySelector('iframe')!;
  expect(frame.title).toBe(`${entry.name} compact`);
  expect(frame.getBoundingClientRect().width).toBe(390);
  expect(frame.getBoundingClientRect().height).toBe(844);
  await expect.poll(() => frame.contentWindow?.innerWidth).toBe(390);
  const query = new URLSearchParams(frame.getAttribute('src')!);
  expect(query.get('screen')).toBe(entry.name);
  expect(query.get('viewport')).toBe('compact');
  expect(frame.getBoundingClientRect().top).toBeGreaterThan(shells()[0]!.getBoundingClientRect().bottom);
});

test('at 1024 wide the compact frame stays inside its container', async () => {
  await page.viewport(1024, 800);
  await render(<ScreenPage entry={fixtureScreen} />);
  const frame = document.querySelector('iframe')!;
  expect(frame.getBoundingClientRect().width).toBe(390);
  expect(frame.getBoundingClientRect().right).toBeLessThanOrEqual(frame.parentElement!.getBoundingClientRect().right);
});

test('the screen page as a whole has no axe violations', async () => {
  await page.viewport(1280, 800);
  const view = await render(<ScreenPage entry={fixtureScreen} />);
  await expectNoAxeViolations(view.container);
});

test.each(screenCases)('%s: the compact frame URL renders only the compact screen', async (_name, entry) => {
  const view = await render(<ScreenPage entry={entry} />);
  const source = document.querySelector('iframe')!.getAttribute('src')!;
  await view.unmount();
  history.replaceState(null, '', source);
  await page.viewport(390, 844);
  const app = await render(<App />);
  expect(shells()).toHaveLength(1);
  expect(shells()[0]!.getAttribute('data-density')).toBe('compact');
  expect(shells()[0]!.getBoundingClientRect().width).toBe(390);
  // The gallery's own navs. A screen has landmarks of its own, such as the tab bar.
  expect(navNames()).not.toContain('Components');
  expect(navNames()).not.toContain('Screens');
  expect(document.querySelector('iframe')).toBeNull();
  await expectNoAxeViolations(app.container);
});

test('the compact frame takes the chosen settings', async () => {
  history.replaceState(null, '', '?screen=Fixture+screen&appearance=dark');
  await render(<App />);
  const query = new URLSearchParams(document.querySelector('iframe')!.getAttribute('src')!);
  expect(query.get('appearance')).toBe('dark');
});

test.each(screenCases)('%s has no axe violations in any appearance, transparency, contrast or size', async (_name, entry) => {
  let runs = 0;
  for (const size of sizes) {
    const matrix = axesMatrix().filter((axes) => axes.size === size);
    runs += await axeOverAxes(entry, async (renderPage) => {
      const view = await renderPage(entry.render(size));
      expect(shells()).toHaveLength(1);
      await expectNoAxeViolations(view.container);
    }, matrix);
  }
  expect(runs).toBe(16);
});

test('the Size choice shows for a component and not for a screen', async () => {
  await render(<App />);
  const size = () => document.querySelector('[role="group"][aria-label="Size"]');
  expect(size()).not.toBeNull();
  await userEvent.click(page.getByRole('button', { name: 'Fixture screen', exact: true }));
  await expect.poll(size).toBeNull();
});

test('the document title names the active entry', async () => {
  await render(<App />);
  await expect.poll(() => document.title).toBe(`${entries[0]!.name} · Anaya`);
  await userEvent.click(page.getByRole('button', { name: 'Fixture screen', exact: true }));
  await expect.poll(() => document.title).toBe('Fixture screen · Anaya');
  expect(new URLSearchParams(location.search).get('screen')).toBe('Fixture screen');
  expect(shells()).toHaveLength(1);
  await userEvent.click(page.getByRole('button', { name: 'Button', exact: true }));
  await expect.poll(() => document.title).toBe('Button · Anaya');
  expect(shells()).toHaveLength(0);
});
