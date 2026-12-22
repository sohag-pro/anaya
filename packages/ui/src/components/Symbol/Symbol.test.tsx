import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { Symbol } from './Symbol';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

function symbols(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('.a-symbol')];
}

test('a squircle takes 28 percent of its size as radius', async () => {
  await render(
    <>
      <Symbol icon="missions" hue="blue" size="md" />
      <Symbol icon="missions" hue="blue" size="lg" />
    </>,
  );
  const [md, lg] = symbols() as [HTMLElement, HTMLElement];
  expect(getComputedStyle(md).width).toBe('28px');
  expect(parseFloat(getComputedStyle(md).borderTopLeftRadius)).toBeCloseTo(7.84, 1);
  expect(parseFloat(getComputedStyle(lg).borderTopLeftRadius)).toBeCloseTo(8.96, 1);
});

test('a circle has a 50 percent radius', async () => {
  await render(<Symbol icon="missions" hue="blue" shape="circle" />);
  expect(find('.a-symbol').style.borderRadius).toBe('');
  expect(getComputedStyle(find('.a-symbol')).borderTopLeftRadius).toBe('50%');
});

test('each hue paints its own gradient and gray is the fallback', async () => {
  await render(
    <>
      <Symbol icon="missions" hue="orange" />
      <Symbol icon="missions" hue="gray" />
      <Symbol icon="missions" hue="blue" />
    </>,
  );
  const [orange, gray, blue] = symbols().map((el) => getComputedStyle(el).backgroundImage) as [string, string, string];
  for (const image of [orange, gray, blue]) expect(image).toMatch(/^linear-gradient\(140deg/);
  expect(new Set([orange, gray, blue]).size).toBe(3);
});

test('the glyph is white with a 1.5 stroke', async () => {
  await render(<Symbol icon="missions" hue="green" />);
  const icon = find('.a-symbol .a-icon');
  expect(getComputedStyle(icon).strokeWidth).toBe('1.5px');
  expect(getComputedStyle(icon).stroke).toBe('rgb(255, 255, 255)');
});

test('a label makes it an image and no label hides it', async () => {
  await render(
    <>
      <Symbol icon="missions" hue="orange" label="Missions" />
      <Symbol icon="missions" hue="red" />
    </>,
  );
  const [named, bare] = symbols() as [HTMLElement, HTMLElement];
  expect(named.getAttribute('role')).toBe('img');
  expect(named.getAttribute('aria-label')).toBe('Missions');
  expect(named.hasAttribute('aria-hidden')).toBe(false);
  expect(bare.getAttribute('aria-hidden')).toBe('true');
  await expectNoAxeViolations(document.body);
});
