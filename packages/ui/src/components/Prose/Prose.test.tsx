import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Prose } from './Prose';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const text = 'First line\nSecond line\n\nA new paragraph with https://example.org/a/very/long/address/that/has/no/spaces/at/all/anywhere/in/it';

test('keeps line breaks, wraps long words and stays selectable, in the body style', async () => {
  await page.viewport(390, 844);
  const view = await render(<Prose>{text}</Prose>);
  const prose = find('.a-prose');
  const style = getComputedStyle(prose);
  expect(prose.textContent).toBe(text);
  expect(style.whiteSpace).toBe('pre-wrap');
  expect(style.overflowWrap).toBe('anywhere');
  expect(style.userSelect).toBe('text');
  expect(style.color).toBe(resolve('var(--text-primary)'));
  expect(prose.scrollWidth).toBeLessThanOrEqual(prose.clientWidth);
  const lineHeight = Number.parseFloat(style.lineHeight);
  expect(prose.getBoundingClientRect().height).toBeGreaterThanOrEqual(lineHeight * 5);
  await expectNoAxeViolations(view.container);
});

test('text is never parsed as markup', async () => {
  await render(<Prose>{'<b>not bold</b>'}</Prose>);
  expect(find('.a-prose').querySelector('b')).toBeNull();
  expect(find('.a-prose').textContent).toBe('<b>not bold</b>');
});

test('the line length stops at the measure token', async () => {
  await page.viewport(1280, 800);
  await render(<Prose>{'word '.repeat(200)}</Prose>);
  const prose = find('.a-prose');
  const probe = document.createElement('div');
  probe.style.font = getComputedStyle(prose).font;
  probe.style.inlineSize = '70ch';
  document.body.append(probe);
  expect(prose.getBoundingClientRect().width).toBeCloseTo(probe.getBoundingClientRect().width, 0);
  probe.remove();
});

test('mono uses the monospace font', async () => {
  await render(<Prose mono>{'12:04:01 starting'}</Prose>);
  const probe = document.createElement('span');
  probe.style.fontFamily = 'var(--font-mono)';
  document.body.append(probe);
  expect(getComputedStyle(find('.a-prose')).fontFamily).toBe(getComputedStyle(probe).fontFamily);
  probe.remove();
});
