import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { Logo } from './Logo';

function find(selector: string): SVGElement {
  const el = document.querySelector<SVGElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('the mark is 24 pixels tall by default and keeps its proportions', async () => {
  await render(<Logo />);
  const box = find('.a-logo').getBoundingClientRect();
  expect(box.height).toBe(24);
  expect(box.width).toBeCloseTo((24 * 69) / 67, 1);
});

test('the sizes step from 16 to 48 pixels', async () => {
  await render(
    <>
      <Logo size="small" />
      <Logo size="large" />
    </>,
  );
  expect(find('.a-logo[data-size="small"]').getBoundingClientRect().height).toBe(16);
  expect(find('.a-logo[data-size="large"]').getBoundingClientRect().height).toBe(48);
});

test('the mark takes the surrounding text color', async () => {
  await render(
    <span style={{ color: 'rgb(255, 0, 0)' }}>
      <Logo />
    </span>,
  );
  expect(getComputedStyle(find('.a-logo path')).stroke).toBe('rgb(255, 0, 0)');
  expect(getComputedStyle(find('.a-logo circle')).fill).toBe('rgb(255, 0, 0)');
});

test('a label names the mark, and without one it is hidden', async () => {
  const view = await render(
    <>
      <Logo label="Anaya" />
      <Logo />
    </>,
  );
  const [named, decorative] = document.querySelectorAll('.a-logo');
  expect(named?.getAttribute('role')).toBe('img');
  expect(named?.getAttribute('aria-label')).toBe('Anaya');
  expect(decorative?.getAttribute('aria-hidden')).toBe('true');
  await expectNoAxeViolations(view.container);
});
