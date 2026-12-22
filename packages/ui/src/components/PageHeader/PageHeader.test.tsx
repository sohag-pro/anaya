import { afterEach, expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { Row } from '../../layout/Row';
import { Button } from '../Button/Button';
import { SearchField } from '../SearchField/SearchField';
import { PageHeader } from './PageHeader';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

afterEach(() => {
  delete document.documentElement.dataset.textSize;
});

const full = (
  <PageHeader
    title="Good evening"
    subtitle="Monday, 8 December"
    actions={
      <Row controls>
        <SearchField aria-label="Search" placeholder="Search" />
        <Button icon="plus" label="New" />
        <Button variant="glass" icon="ellipsis" label="More" />
      </Row>
    }
  />
);

test('the header holds an h1 title and a secondary subtitle', async () => {
  await page.viewport(1280, 800);
  await render(full);
  const header = find('header.a-page-header');
  const title = find('h1.a-page-header-title');
  expect(header.contains(title)).toBe(true);
  expect(title.textContent).toBe('Good evening');
  const subtitle = find('.a-page-header-subtitle');
  expect(subtitle.textContent).toBe('Monday, 8 December');
  expect(getComputedStyle(subtitle).fontSize).toBe('12px');
  expect(getComputedStyle(subtitle).color).not.toBe(getComputedStyle(title).color);
});

test('the title is 30px on a line of 36px at 1280 and 34px at 390', async () => {
  await page.viewport(1280, 800);
  await render(full);
  const style = getComputedStyle(find('.a-page-header-title'));
  expect(style.fontSize).toBe('30px');
  expect(style.lineHeight).toBe('36px');
  await page.viewport(390, 800);
  expect(getComputedStyle(find('.a-page-header-title')).fontSize).toBe('34px');
});

test('the actions sit at the inline end, centred against the header', async () => {
  await page.viewport(1280, 800);
  await render(full);
  const header = find('.a-page-header').getBoundingClientRect();
  const actions = find('.a-page-header-actions').getBoundingClientRect();
  expect(Math.abs(actions.right - header.right)).toBeLessThan(1);
  expect(Math.abs(actions.top + actions.height / 2 - (header.top + header.height / 2))).toBeLessThan(1);
});

test('a 120-character unbroken title keeps the page width', async () => {
  await page.viewport(1280, 800);
  await render(<PageHeader title={'W'.repeat(120)} actions={<Button icon="plus" label="New" />} />);
  const root = document.documentElement;
  expect(root.scrollWidth).toBeLessThanOrEqual(root.clientWidth);
  expect(find('.a-page-header').getBoundingClientRect().right).toBeLessThanOrEqual(root.clientWidth);
});

test('at the largest text size the title scales and wraps instead of overflowing', async () => {
  document.documentElement.dataset.textSize = 'largest';
  await page.viewport(1280, 800);
  await render(<PageHeader title="Good evening, and welcome back to your command center for the week ahead" />);
  expect(getComputedStyle(find('.a-page-header-title')).fontSize).toBe('37.5px');
  await page.viewport(390, 800);
  const title = find('.a-page-header-title');
  expect(getComputedStyle(title).fontSize).toBe('42.5px');
  expect(title.getBoundingClientRect().height).toBeGreaterThan(51);
  const root = document.documentElement;
  expect(root.scrollWidth).toBeLessThanOrEqual(root.clientWidth);
});

test('passes axe', async () => {
  await page.viewport(1280, 800);
  const view = await render(full);
  await expectNoAxeViolations(view.container);
});
