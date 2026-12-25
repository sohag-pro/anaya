import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../test/a11y';
import { resolve } from '../../test/css';
import { Card, CardHeader, Columns, Grid, Page, Row, Stack } from '../index';

const items = ['One', 'Two', 'Three', 'Four'].map((text) => <span key={text}>{text}</span>);

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

test('Stack gap defaults to the stack token and follows the gap prop', async () => {
  const view = await render(<Stack>{items}</Stack>);
  expect(getComputedStyle(find('.a-stack')).rowGap).toBe('12px');
  await view.rerender(<Stack gap="lg">{items}</Stack>);
  expect(getComputedStyle(find('.a-stack')).rowGap).toBe('16px');
  await view.rerender(<Stack gap="section">{items}</Stack>);
  expect(getComputedStyle(find('.a-stack')).rowGap).toBe('14px');
  await page.viewport(390, 844);
  expect(getComputedStyle(find('.a-stack')).rowGap).toBe('24px');
});

test('Stack as a list gets the list role', async () => {
  await render(<Stack as="ul">{items}</Stack>);
  expect(find('.a-stack').getAttribute('role')).toBe('list');
});

test('Row with wrapAfter keeps items whole and wraps them with that gap between lines', async () => {
  await render(
    <div style={{ inlineSize: '120px' }}>
      <Row wrapAfter="lg">
        <span>First action</span>
        <span>Second action</span>
      </Row>
    </div>,
  );
  const row = find('.a-row');
  expect(getComputedStyle(row).flexWrap).toBe('wrap');
  expect(getComputedStyle(row).rowGap).toBe('16px');
  const [a, b] = [...row.children] as HTMLElement[];
  expect(getComputedStyle(a!).minInlineSize).toBe('max-content');
  expect(b!.getBoundingClientRect().top).toBeGreaterThan(a!.getBoundingClientRect().bottom);
});

test('Row controls lifts a small gap to the small step and sets data-controls', async () => {
  await render(
    <Row controls gap="2xs">
      {items}
    </Row>,
  );
  expect(find('.a-row').dataset.controls).toBe('true');
  expect(getComputedStyle(find('.a-row')).columnGap).toBe('8px');
});

test('Row justifies and wraps', async () => {
  await render(
    <Row justify="between" wrap>
      {items}
    </Row>,
  );
  const style = getComputedStyle(find('.a-row'));
  expect(style.justifyContent).toBe('space-between');
  expect(style.flexWrap).toBe('wrap');
});

test('Grid puts four medium items in one row of at least 240px', async () => {
  await render(
    <div style={{ inlineSize: '1000px' }}>
      <Grid min="md">{items}</Grid>
    </div>,
  );
  const rects = [...find('.a-grid').children].map((child) => child.getBoundingClientRect());
  expect(new Set(rects.map((r) => r.top)).size).toBe(1);
  for (const rect of rects) expect(rect.width).toBeGreaterThanOrEqual(240);
});

test('Columns split by ratio and stack when narrow', async () => {
  const view = await render(
    <div style={{ inlineSize: '900px' }}>
      <Columns ratio="2:1">{items.slice(0, 2)}</Columns>
    </div>,
  );
  const widths = () => [...find('.a-columns').children].map((child) => child.getBoundingClientRect().width);
  const [first, second] = widths();
  expect(Math.abs(first! - 2 * second!)).toBeLessThanOrEqual(1);
  await view.rerender(
    <div style={{ inlineSize: '500px' }}>
      <Columns ratio="2:1">{items.slice(0, 2)}</Columns>
    </div>,
  );
  expect(widths()).toEqual([500, 500]);
});

test('Columns counts the children of a fragment as columns', async () => {
  await render(
    <Columns ratio="1:1:1">
      <>
        <div>One</div>
        <div>Two</div>
        <div>Three</div>
      </>
    </Columns>,
  );
  expect(find('.a-columns').children).toHaveLength(3);
});

test('Page insets and caps its width, and reserves space for the tab bar when compact', async () => {
  await render(<Page>{items}</Page>);
  let style = getComputedStyle(find('.a-page'));
  expect(style.paddingInlineStart).toBe('24px');
  expect(style.maxInlineSize).toBe('1280px');
  await page.viewport(390, 844);
  style = getComputedStyle(find('.a-page'));
  expect(style.paddingInlineStart).toBe('16px');
  expect(style.paddingBlockEnd).toBe('120px');
});

test('Page narrows for long text and for a single form', async () => {
  await render(
    <>
      <Page width="readable">{items}</Page>
      <Page width="narrow">{items}</Page>
    </>,
  );
  expect(getComputedStyle(find('.a-page[data-width="readable"]')).maxInlineSize).toBe('672px');
  expect(getComputedStyle(find('.a-page[data-width="narrow"]')).maxInlineSize).toBe('416px');
});

test('base styles set body type, color, root size, backdrop and the focus ring', async () => {
  await render(<div tabIndex={0}>Focusable</div>);
  const body = getComputedStyle(document.body);
  expect(body.fontSize).toBe(resolve('var(--type-body)', 'font', 'font-size'));
  expect(body.color).toBe(resolve('var(--text-primary)'));
  const root = getComputedStyle(document.documentElement);
  expect(root.fontSize).toBe('16px');
  expect(root.backgroundImage).toBe(resolve('var(--backdrop)', 'background', 'background-image'));
  await userEvent.tab();
  const focused = getComputedStyle(find('[tabindex]'));
  expect(document.activeElement).toBe(find('[tabindex]'));
  expect(focused.outlineWidth).toBe('3px');
  expect(focused.outlineStyle).toBe('solid');
});

test('layout does not scroll sideways at 320px (WCAG 1.4.10)', async () => {
  await page.viewport(320, 640);
  // The lg minimum, 20rem, is wider than the 288px content box, so only the grid's min(100%, …) guard keeps it in.
  await render(
    <Page>
      <Stack>
        <Columns>{items.slice(0, 2)}</Columns>
        <Grid min="lg">
          <Card>
            <CardHeader title={'Donaudampfschifffahrtsgesellschaft'.repeat(4)} />
          </Card>
          {items}
        </Grid>
      </Stack>
    </Page>,
  );
  expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(320);
});

test('a page of rows has no axe violations', async () => {
  const view = await render(
    <Page>
      <Stack>
        <Row>{items}</Row>
        <Row justify="between">{items}</Row>
      </Stack>
    </Page>,
  );
  await expectNoAxeViolations(view.container);
});
