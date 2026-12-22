import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { AppShell } from '../AppShell/AppShell';
import { ScrollEdge } from './ScrollEdge';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

const shell = (position: 'top' | 'bottom' = 'top') => (
  <AppShell toolbar={<div>Top</div>}>
    <ScrollEdge position={position} />
    <div style={{ height: 1200 }}>Content</div>
  </AppShell>
);

test('Review Focus 1: the top edge is hidden at scrollTop 0, shown at 1 and hidden again after scrolling back', async () => {
  await page.viewport(1280, 800);
  await render(shell());
  const scroller = find('.a-app-shell-scroll');
  const edge = find('.a-scroll-edge');
  await frame();
  expect(getComputedStyle(edge).opacity).toBe('0');
  scroller.scrollTo(0, 1);
  await frame();
  expect(getComputedStyle(edge).opacity).toBe('1');
  scroller.scrollTo(0, 0);
  await frame();
  expect(getComputedStyle(edge).opacity).toBe('0');
});

test('the edge blurs what is behind it and masks itself with the token gradient', async () => {
  await render(<ScrollEdge />);
  const style = getComputedStyle(find('.a-scroll-edge'));
  expect(style.backdropFilter).toBe('blur(10px)');
  expect(style.maskImage).toContain('linear-gradient');
  expect(style.opacity).toBe('0');
});

test('height defaults by position and the props override it', async () => {
  await page.viewport(390, 844);
  const view = await render(<ScrollEdge position="bottom" />);
  expect(getComputedStyle(find('.a-scroll-edge')).height).toBe('132px');
  await view.rerender(<ScrollEdge position="top" />);
  expect(getComputedStyle(find('.a-scroll-edge')).height).toBe('64px');
  await view.rerender(<ScrollEdge position="top" height="40px" mask="linear-gradient(black, black)" />);
  const style = getComputedStyle(find('.a-scroll-edge'));
  expect(style.height).toBe('40px');
  expect(style.maskImage).toBe('linear-gradient(rgb(0, 0, 0), rgb(0, 0, 0))');
});

test('the edge is decorative and passes axe', async () => {
  const view = await render(shell());
  expect(find('.a-scroll-edge').getAttribute('aria-hidden')).toBe('true');
  await expectNoAxeViolations(view.container);
});
