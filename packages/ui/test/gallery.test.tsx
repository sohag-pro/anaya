import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { combinations, comboKey } from '@anaya/ui/gallery';
import { App } from '../gallery/App';
import { ComponentPage } from '../gallery/ComponentPage';
import { entries } from '../gallery/entries';
import { readState, writeState, type GalleryState } from '../gallery/url';
import * as ui from '../src/index';
import { applySettings, type UiSettings } from '../src/settings';
import { expectNoAxeViolations } from './a11y';

const baseSettings: UiSettings = {
  appearance: 'system',
  accent: 'blue',
  textSize: 'default',
  reduceTransparency: false,
  increaseContrast: false,
  reduceMotion: false,
};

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
    const cell = document.querySelector(`[data-gallery-combo="${comboKey(combo)}"]`);
    expect(cell?.querySelector(`.a-${kebab(entry.name)}`), comboKey(combo)).not.toBeNull();
  }
});

test.each(entries.map((e) => [e.name, e] as const))('%s shows its markup and its extras under h3 labels', async (_name, entry) => {
  await render(<ComponentPage entry={entry} />);
  expect(document.querySelector('h2')?.textContent).toBe(entry.name);
  const code = document.querySelector('[data-gallery-combo] details code');
  expect(code?.textContent).toContain('a-');
  const labels = [...document.querySelectorAll('h3')].map((h) => h.textContent);
  expect(labels).toEqual((entry.extras ?? []).map((extra) => extra.label));
});

test.each(['light', 'dark'] as const)('every entry has no axe violations in %s', async (appearance) => {
  applySettings({ ...baseSettings, appearance });
  for (const entry of entries) {
    const view = await render(<ComponentPage entry={entry} />);
    await expectNoAxeViolations(view.container);

  }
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
  };
  expect(readState(writeState(state))).toEqual(state);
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
