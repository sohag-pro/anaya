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

const shell = (
  <AppShell toolbar={<div>Top</div>}>
    <ScrollEdge />
    <div style={{ height: 1200 }}>Content</div>
  </AppShell>
);

test('the top edge fades in once content scrolls and is gone again at the top', async () => {
  await page.viewport(1280, 800);
  await render(shell);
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

test('the top edge stays put while the content scrolls under it', async () => {
  await page.viewport(1280, 800);
  await render(shell);
  const scroller = find('.a-app-shell-scroll');
  const edge = find('.a-scroll-edge');
  scroller.scrollTo(0, 0);
  await frame();
  const before = edge.getBoundingClientRect().top;
  scroller.scrollTo(0, 200);
  await frame();
  expect(scroller.scrollTop).toBe(200);
  expect(edge.getBoundingClientRect().top).toBe(before);
  expect(find('.a-app-shell-content > div:nth-child(2)').getBoundingClientRect().top).toBe(before - 200);
});

test('the edge blurs what is behind it and masks itself with the token gradient', async () => {
  await render(<ScrollEdge />);
  const style = getComputedStyle(find('.a-scroll-edge'));
  expect(style.backdropFilter).toBe('blur(10px)');
  expect(style.maskImage).toContain('linear-gradient');
  expect(style.opacity).toBe('0');
});

test('the height defaults to the toolbar token and the props override it', async () => {
  const view = await render(<ScrollEdge />);
  expect(getComputedStyle(find('.a-scroll-edge')).height).toBe('64px');
  await view.rerender(<ScrollEdge height="40px" mask="linear-gradient(black, black)" />);
  const style = getComputedStyle(find('.a-scroll-edge'));
  expect(style.height).toBe('40px');
  expect(style.maskImage).toBe('linear-gradient(rgb(0, 0, 0), rgb(0, 0, 0))');
});

test('the edge is decorative and passes axe', async () => {
  const view = await render(shell);
  expect(find('.a-scroll-edge').getAttribute('aria-hidden')).toBe('true');
  await expectNoAxeViolations(view.container);
});
