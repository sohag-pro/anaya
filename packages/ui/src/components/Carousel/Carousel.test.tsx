import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia } from '../../../test/css';
import { Carousel } from './Carousel';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const track = () => find('.a-carousel-track');
const items = () => [...document.querySelectorAll<HTMLElement>('.a-carousel-item')];

async function setup() {
  await page.viewport(390, 844);
  const view = await render(
    <Carousel ariaLabel="Needs you">
      <p>First</p>
      <p>Second</p>
      <p>Third</p>
    </Carousel>,
  );
  track().focus();
  return view;
}

/** The distance from one snap point to the next: the item and the gap after it. */
const step = () => items()[0]!.getBoundingClientRect().width + Number.parseFloat(getComputedStyle(track()).columnGap);

test('at 390 wide one item shows whole and the next one in part', async () => {
  await setup();
  const view = track().getBoundingClientRect();
  const [first, second] = items().map((item) => item.getBoundingClientRect());
  expect(first!.width).toBe(288);
  expect(step()).toBe(300);
  expect(first!.left - view.left).toBe(16);
  expect(first!.right).toBeLessThan(view.right);
  expect(second!.left).toBeLessThan(view.right);
  expect(second!.right).toBeGreaterThan(view.right);
});

test('arrow-right and arrow-left move one snap, keeping the page inset', async () => {
  await setup();
  expect(track().scrollLeft).toBe(0);
  await userEvent.keyboard('{ArrowRight}');
  await expect.poll(() => track().scrollLeft).toBe(step());
  expect(items()[1]!.getBoundingClientRect().left - track().getBoundingClientRect().left).toBe(16);
  await userEvent.keyboard('{ArrowLeft}');
  await expect.poll(() => track().scrollLeft).toBe(0);
});

test('in right-to-left, arrow-left moves to the next item', async () => {
  document.documentElement.dir = 'rtl';
  await setup();
  await userEvent.keyboard('{ArrowLeft}');
  await expect.poll(() => track().scrollLeft).toBe(-step());
});

const behaviors = [
  ['smooth', 'when motion is allowed', async () => {}],
  ['instant', 'when the system reduces motion', () => emulateMedia({ 'prefers-reduced-motion': 'reduce' })],
  ['instant', 'when Settings reduces motion', async () => void (document.documentElement.dataset.motion = 'reduced')],
] as const;

test.each(behaviors)('an arrow key scrolls with %s behavior %s', async (behavior, _when, prepare) => {
  await emulateMedia({ 'prefers-reduced-motion': 'no-preference' });
  await prepare();
  await setup();
  const scrollBy = vi.spyOn(track(), 'scrollBy');
  await userEvent.keyboard('{ArrowRight}');
  expect(scrollBy).toHaveBeenCalledExactlyOnceWith({ left: 300, behavior });
});

test('arrow keys with a modifier, or from inside an item, are left alone', async () => {
  await page.viewport(390, 844);
  await render(
    <Carousel ariaLabel="Needs you">
      <input aria-label="Reply" />
      <p>Second</p>
    </Carousel>,
  );
  const scrollBy = vi.spyOn(track(), 'scrollBy');
  find('input').focus();
  await userEvent.keyboard('{ArrowRight}');
  track().focus();
  await userEvent.keyboard('{Alt>}{ArrowRight}{/Alt}');
  expect(scrollBy).not.toHaveBeenCalled();
});

test('the track snaps each item to its start', async () => {
  await setup();
  expect(getComputedStyle(track()).scrollSnapType).toBe('inline mandatory');
  expect(items()).toHaveLength(3);
  for (const item of items()) expect(getComputedStyle(item).scrollSnapAlign).toBe('start');
});

test('it is one tab stop', async () => {
  await render(
    <>
      <Carousel ariaLabel="Needs you">
        {['a', 'b', 'c', 'd', 'e', 'f'].map((id) => (
          <p key={id}>{id}</p>
        ))}
      </Carousel>
      <button type="button">After</button>
    </>,
  );
  await userEvent.tab();
  expect(document.activeElement).toBe(track());
  // The ring is drawn on the root, outside the mask.
  expect(getComputedStyle(find('.a-carousel')).outlineStyle).toBe('solid');
  expect(getComputedStyle(track()).outlineStyle).toBe('none');
  await userEvent.tab();
  expect(document.activeElement).toBe(find('button'));
});

test('it is a named region and axe finds no violations', async () => {
  const view = await setup();
  await expect.element(page.getByRole('region', { name: 'Needs you' })).toBeInTheDocument();
  await expectNoAxeViolations(view.container);
});

test('a falsy child makes no empty slide', async () => {
  await render(
    <Carousel ariaLabel="Needs you">
      <p key="first">First</p>
      {false}
      {null}
      <p key="second">Second</p>
    </Carousel>,
  );
  expect(items().map((item) => item.textContent)).toEqual(['First', 'Second']);
});

test('nothing masks or filters the items, so glass inside still blurs the page behind', async () => {
  await setup();
  // Any of these makes an ancestor the backdrop root, which cuts a child's backdrop-filter off from the page.
  for (const element of [find('.a-carousel'), track(), ...items()]) {
    const style = getComputedStyle(element);
    expect(style.maskImage).toBe('none');
    expect(style.filter).toBe('none');
    expect(style.backdropFilter).toBe('none');
    expect(style.opacity).toBe('1');
  }
});
