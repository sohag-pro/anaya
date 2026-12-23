import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { missions } from '../content/overview';
import { List } from '@anaya/ui';
import { expectCompositionOnly } from './source-scan';
import { MissionRow } from './MissionRow';
// Oxlint does not know Vite's ?raw.
// oxlint-disable-next-line import/default
import source from './MissionRow.tsx?raw';

test('renders the building mission as a pressable row with stage and progress', async () => {
  const onPress = vi.fn();
  const view = await render(
    <List>
      <MissionRow mission={missions[0]!} onPress={onPress} />
    </List>,
  );
  const row = document.querySelector<HTMLElement>('.a-list-row')!;
  expect(row.tagName).toBe('BUTTON');
  expect(row.hasAttribute('data-interactive')).toBe(true);
  for (const text of ['Rate-limit the public API', 'acme/api #139', '3 of 5 tasks merged, 2 agents working', '47 min']) {
    expect(row.textContent).toContain(text);
  }
  const status = row.querySelector('.a-status-label')!;
  expect(status.textContent).toBe('Building');
  expect(status.querySelector('.a-dot')!.getAttribute('data-hue')).toBe('blue');
  expect(status.querySelector('.a-dot')!.hasAttribute('data-live')).toBe(true);
  const bar = row.querySelector('.a-progress-bar')!;
  expect(bar.getAttribute('aria-valuenow')).toBe('60');
  expect(bar.getAttribute('aria-valuemax')).toBe('100');
  expect(bar.getBoundingClientRect().width).toBeGreaterThan(100);
  await userEvent.click(page.elementLocator(row));
  expect(onPress).toHaveBeenCalledTimes(1);
  await expectNoAxeViolations(view.container);
});

test('a waiting mission does not pulse', async () => {
  await render(
    <List>
      <MissionRow mission={missions[2]!} />
    </List>,
  );
  expect(document.querySelector('.a-dot')!.hasAttribute('data-live')).toBe(false);
});

test('MissionRow only composes @anaya/ui', () => {
  expectCompositionOnly(source);
});
