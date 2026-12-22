import { afterEach, expect, test, vi } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { AppShell } from '../AppShell/AppShell';
import { ProgressBar } from './ProgressBar';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const fill = () => getComputedStyle(find('.a-progress-bar-value')).backgroundColor;
const color = (token: string) => resolve(`var(${token})`, 'background-color');

afterEach(async () => {
  vi.useRealTimers();
  await emulateMedia({ 'forced-colors': 'none' });
});

test('the value paints its share of the track in the accent', async () => {
  await render(<ProgressBar value={0.6} label="Upload" />);
  const track = find('.a-progress-bar').getBoundingClientRect();
  const value = find('.a-progress-bar-value').getBoundingClientRect();
  expect(track.height).toBe(6);
  expect(value.width).toBeCloseTo(track.width * 0.6, 1);
  expect(value.left).toBe(track.left);
  expect(fill()).toBe(color('--accent-solid'));
});

test('max scales the value, and a value past it fills the track', async () => {
  const view = await render(<ProgressBar value={3} max={12} label="Steps" />);
  const share = () => find('.a-progress-bar-value').getBoundingClientRect().width / find('.a-progress-bar').getBoundingClientRect().width;
  expect(share()).toBeCloseTo(0.25, 2);
  await view.rerender(<ProgressBar value={20} max={12} label="Steps" />);
  expect(share()).toBeCloseTo(1, 2);
});

test('a value just short of max does not paint as complete', async () => {
  await render(<ProgressBar value={0.996} label="Upload" />);
  const track = find('.a-progress-bar').getBoundingClientRect();
  const value = find('.a-progress-bar-value').getBoundingClientRect();
  expect(value.width).toBeCloseTo(track.width * 0.996, 1);
});

test('a tone paints its solid', async () => {
  await render(<ProgressBar value={0.5} tone="critical" label="Disk" />);
  expect(fill()).toBe(color('--tone-critical-solid'));
});

test('a hue paints that hue', async () => {
  await render(<ProgressBar value={0.5} hue="teal" label="Disk" />);
  expect(fill()).toBe(color('--hue-teal'));
});

test('when both are set the hue wins and dev warns', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  try {
    await render(<ProgressBar value={0.5} tone="critical" hue="teal" label="Disk" />);
    expect(fill()).toBe(color('--hue-teal'));
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('hue takes precedence'));
  } finally {
    warn.mockRestore();
  }
});

test('it is a labelled progressbar with its value, and passes axe', async () => {
  const view = await render(<ProgressBar value={3} max={12} label="Mission progress" />);
  const bar = find('[role="progressbar"]');
  expect(bar.getAttribute('aria-label')).toBe('Mission progress');
  expect(bar.getAttribute('aria-valuenow')).toBe('3');
  expect(bar.getAttribute('aria-valuemax')).toBe('12');
  await expectNoAxeViolations(view.container);
});

test('forced colors keep the value visible', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<ProgressBar value={0.5} label="Disk" />);
  expect(fill()).toBe(resolve('CanvasText', 'background-color'));
});

test('Review Focus 5: quick changes announce once through the shell, then the latest after the window', async () => {
  const bar = (value: number) => (
    <AppShell>
      <ProgressBar value={value} label="Mission 139" live={{ source: 'mission-139' }} />
    </AppShell>
  );
  const view = await render(bar(0.2));
  const region = find('[aria-live="polite"]');
  expect(region.textContent).toBe('');

  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] });
  const heard: string[] = [];
  const listen = () => {
    const text = region.textContent ?? '';
    if (text && text !== heard.at(-1)) heard.push(text);
  };
  await view.rerender(bar(0.5));
  listen();
  await vi.advanceTimersByTimeAsync(200);
  await view.rerender(bar(0.8));
  listen();
  await vi.advanceTimersByTimeAsync(200);
  listen();
  expect(heard).toEqual(['Mission 139: 50%']);

  await vi.advanceTimersByTimeAsync(10_000);
  expect(region.textContent).toBe('Mission 139: 80%');
});

test('without live it stays silent', async () => {
  const bar = (value: number) => (
    <AppShell>
      <ProgressBar value={value} label="Quiet" />
    </AppShell>
  );
  const view = await render(bar(0.2));
  await view.rerender(bar(0.5));
  expect(find('[aria-live="polite"]').textContent).toBe('');
});
