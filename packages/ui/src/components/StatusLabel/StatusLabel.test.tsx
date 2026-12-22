import { expect, test, vi } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { StatusLabel } from './StatusLabel';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const dot = () => getComputedStyle(find('.a-status-label .a-dot'));
const color = (token: string) => resolve(`var(${token})`, 'background-color');

test('a live blue dot sits beside the word', async () => {
  await render(<StatusLabel label="Building" hue="blue" live />);
  expect(find('.a-status-label').textContent).toBe('Building');
  expect(dot().backgroundColor).toBe(color('--hue-blue'));
  expect(dot().animationName).toBe('a-dot-pulse');
  const gap = find('.a-status-label .a-text').getBoundingClientRect().left - find('.a-dot').getBoundingClientRect().right;
  expect(gap).toBe(Number.parseFloat(resolve('var(--gap-xs)', 'width')));
});

test('a tone colors the dot, without a warning', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  try {
    await render(<StatusLabel label="Failed" tone="critical" />);
    expect(dot().backgroundColor).toBe(color('--tone-critical-hue'));
    expect(dot().animationName).toBe('none');
    expect(warn).not.toHaveBeenCalled();
  } finally {
    warn.mockRestore();
  }
});

test('without a tone or a hue the dot is neutral', async () => {
  await render(<StatusLabel label="Idle" />);
  expect(dot().backgroundColor).toBe(color('--tone-neutral-hue'));
});

test('when both are set the hue wins and dev warns', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  try {
    await render(<StatusLabel label="Building" tone="critical" hue="teal" />);
    expect(dot().backgroundColor).toBe(color('--hue-teal'));
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('StatusLabel: both tone and hue set'));
  } finally {
    warn.mockRestore();
  }
});

test('axe finds no violations', async () => {
  const view = await render(<StatusLabel label="Building" hue="blue" live />);
  await expectNoAxeViolations(view.container);
});
