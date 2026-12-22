import { afterEach, expect, test, vi } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { applySettings } from '../../settings';
import { Dot } from './Dot';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const settings = (reduceMotion: boolean) =>
  applySettings({ appearance: 'light', accent: 'blue', textSize: 'default', reduceTransparency: false, increaseContrast: false, reduceMotion });

afterEach(async () => {
  settings(false);
  await emulateMedia({ 'forced-colors': 'none' });
});

test('a dot is an 8 pixel circle', async () => {
  await render(<Dot />);
  const style = getComputedStyle(find('.a-dot'));
  expect(style.width).toBe('8px');
  expect(style.height).toBe('8px');
  expect(style.borderTopLeftRadius).toBe('50%');
});

test('a tone paints its hue and neutral is the default', async () => {
  await render(
    <>
      <Dot tone="critical" />
      <Dot />
    </>,
  );
  const [critical, neutral] = [...document.querySelectorAll<HTMLElement>('.a-dot')] as [HTMLElement, HTMLElement];
  expect(getComputedStyle(critical).backgroundColor).toBe(resolve('var(--tone-critical-hue)', 'background-color'));
  expect(getComputedStyle(neutral).backgroundColor).toBe(resolve('var(--tone-neutral-hue)', 'background-color'));
});

test('a hue paints that hue', async () => {
  await render(<Dot hue="purple" />);
  expect(getComputedStyle(find('.a-dot')).backgroundColor).toBe(resolve('var(--hue-purple)', 'background-color'));
});

test('when both are set the hue wins and dev warns', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  await render(<Dot tone="critical" hue="purple" />);
  expect(getComputedStyle(find('.a-dot')).backgroundColor).toBe(resolve('var(--hue-purple)', 'background-color'));
  expect(warn).toHaveBeenCalledWith(expect.stringContaining('hue takes precedence'));
  warn.mockRestore();
});

test('a live dot pulses over 2.4 seconds and a still dot does not animate', async () => {
  await render(
    <>
      <Dot live />
      <Dot />
    </>,
  );
  const [live, still] = [...document.querySelectorAll<HTMLElement>('.a-dot')] as [HTMLElement, HTMLElement];
  const style = getComputedStyle(live);
  expect(style.animationName).toBe('a-dot-pulse');
  expect(style.animationDuration).toBe('2.4s');
  expect(style.animationIterationCount).toBe('infinite');
  expect(getComputedStyle(still).animationName).toBe('none');
});

test('with reduce motion the pulse runs at the fast duration', async () => {
  settings(true);
  await render(<Dot live />);
  expect(getComputedStyle(find('.a-dot')).animationDuration).toBe('0.15s');
});

test('a label makes it an image and no label hides it', async () => {
  await render(
    <>
      <Dot tone="success" label="Online" />
      <Dot tone="info" />
    </>,
  );
  const [named, bare] = [...document.querySelectorAll('.a-dot')] as [HTMLElement, HTMLElement];
  expect(named.getAttribute('role')).toBe('img');
  expect(named.getAttribute('aria-label')).toBe('Online');
  expect(bare.getAttribute('aria-hidden')).toBe('true');
});

test('axe finds no violations', async () => {
  const view = await render(
    <>
      <Dot tone="success" label="Online" live />
      <Dot hue="blue" />
    </>,
  );
  await expectNoAxeViolations(view.container);
});

test('under forced colors the dot keeps a solid fill in the text color', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Dot tone="success" />);
  const style = getComputedStyle(find('.a-dot'));
  expect(style.backgroundColor).not.toBe('rgba(0, 0, 0, 0)');
  expect(style.backgroundColor).toBe(resolve('CanvasText', 'background-color'));
});
