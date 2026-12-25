import { StrictMode } from 'react';
import { expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { Map, type MapMarker, type MapProps } from './Map';
import { sampleMoving, sampleParked, sampleTrail } from './Map.gallery';

// A blank tile, so the tests never reach a tile server.
const blank = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=';

const markers = () => [...document.querySelectorAll<HTMLElement>('.a-map-marker')];
const box = (el: Element) => el.getBoundingClientRect();
const canvas = () => document.querySelector('.a-map-canvas')!;
const pane = () => document.querySelector<HTMLElement>('.leaflet-map-pane')!;
const centerOf = (el: Element) => {
  const r = box(el);
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
};

function TestMap(props: Partial<MapProps>) {
  return <Map label="Car positions" markers={[]} tileUrl={blank} {...props} />;
}

/** Leaflet loads in an effect, so the markers appear a moment after the first render. */
const ready = (count: number) => expect.poll(() => markers().length).toBe(count);

test('it is a labelled region, its markers are named images, and it passes axe', async () => {
  const view = await render(<TestMap markers={[sampleMoving, sampleParked]} trail={sampleTrail} />);
  await ready(2);
  const region = document.querySelector('.a-map')!;
  expect(region.getAttribute('role')).toBe('region');
  expect(region.getAttribute('aria-label')).toBe('Car positions');
  expect(markers().map((m) => [m.getAttribute('role'), m.getAttribute('aria-label')])).toEqual([
    ['img', 'Blue hatchback, Moving, 32 km/h'],
    ['img', 'White van, Parked for 2 hours'],
  ]);
  await expectNoAxeViolations(view.container);
});

test("Leaflet's stylesheet loads with the map, once, and the map's own rules win over it", async () => {
  await render(<TestMap markers={[sampleParked]} />);
  await ready(1);
  await render(<TestMap markers={[sampleMoving]} />);
  await ready(2);
  expect(document.querySelectorAll('style[data-anaya-leaflet]')).toHaveLength(1);
  expect(getComputedStyle(document.querySelector('.leaflet-pane')!).position).toBe('absolute');
  // Leaflet paints its container #ddd and sets its own font size
  expect(getComputedStyle(canvas()).backgroundColor).toBe(resolve('var(--map-background)', 'background-color'));
  expect(getComputedStyle(canvas()).fontSize).toBe(resolve('var(--map-overlay-font)', 'font', 'font-size'));
});

test('a regular map is 260 px at the least and a tall one 320 px', async () => {
  await page.viewport(1280, 400);
  await render(<TestMap />);
  expect(box(document.querySelector('.a-map')!).height).toBe(260);
  await render(<TestMap size="tall" />);
  expect(box(document.querySelectorAll('.a-map')[1]!).height).toBe(320);
});

test('with no markers the empty message shows over the map', async () => {
  await render(<TestMap emptyMessage="No positions yet." />);
  await expect.poll(() => document.querySelector('.leaflet-map-pane')).not.toBeNull();
  expect(document.querySelector('.a-map-message')!.textContent).toBe('No positions yet.');
  expect(markers()).toHaveLength(0);
});

test('a heading draws a rotated arrow and no heading a dot, in the tone', async () => {
  await render(<TestMap markers={[sampleMoving, sampleParked]} />);
  await ready(2);
  const [moving, parked] = markers();
  const arrow = moving!.querySelector('.a-map-arrow')!;
  expect(getComputedStyle(arrow).rotate).toBe('20deg');
  // Rotated by 20 degrees, the 26 px square is a little wider
  expect(box(arrow).width).toBeGreaterThan(26);
  expect(getComputedStyle(arrow.querySelector('path')!).fill).toBe(resolve('var(--tone-success-mark)'));
  const dot = parked!.querySelector('.a-map-dot')!;
  expect(getComputedStyle(dot).backgroundColor).toBe(resolve('var(--tone-neutral-solid)', 'background-color'));
  expect(box(dot).width).toBe(14);
});

test('one marker centers the view at zoom 15', async () => {
  const view = await render(<TestMap markers={[sampleParked]} />);
  await ready(1);
  const at = centerOf(markers()[0]!.querySelector('.a-map-dot')!);
  const middle = centerOf(canvas());
  expect(at.x).toBeCloseTo(middle.x, 0);
  expect(at.y).toBeCloseTo(middle.y, 0);
  // The tile URL prop names the zoom of each tile it loads
  await view.unmount();
  await render(<TestMap markers={[sampleParked]} tileUrl={`${blank}#{z}`} />);
  await expect.poll(() => document.querySelector('.a-map-tiles img')?.getAttribute('src')).toBe(`${blank}#15`);
});

test('several markers fit inside the padding', async () => {
  await render(<TestMap markers={[sampleMoving, sampleParked]} />);
  await ready(2);
  const frame = box(canvas());
  for (const marker of markers()) {
    const at = centerOf(marker.firstElementChild!);
    expect(at.x).toBeGreaterThanOrEqual(frame.left + 35);
    expect(at.x).toBeLessThanOrEqual(frame.right - 35);
    expect(at.y).toBeGreaterThanOrEqual(frame.top + 35);
    expect(at.y).toBeLessThanOrEqual(frame.bottom - 35);
  }
});

test('the view fits once: later positions move the markers in place and leave the view alone', async () => {
  const view = await render(<TestMap markers={[sampleParked]} />);
  await ready(1);
  const before = pane().style.transform;
  const element = markers()[0]!;
  const was = centerOf(element.firstElementChild!);

  const moved: MapMarker[] = [
    { ...sampleParked, lat: sampleParked.lat + 0.002, detail: 'Moving, 12 km/h', heading: 90 },
    { ...sampleMoving, lat: 23.9, lng: 90.6 },
  ];
  await view.rerender(<TestMap markers={moved} />);
  await ready(2);
  expect(pane().style.transform).toBe(before);
  // The same element, moved north and drawn as an arrow, with its new name
  expect(markers()[0]).toBe(element);
  expect(centerOf(element.firstElementChild!).y).toBeLessThan(was.y - 10);
  expect(element.querySelector('.a-map-arrow')).not.toBeNull();
  expect(element.getAttribute('aria-label')).toBe('White van, Moving, 12 km/h');

  await view.rerender(<TestMap markers={[moved[1]!]} />);
  await ready(1);
  expect(markers()[0]!.getAttribute('aria-label')).toBe('Blue hatchback, Moving, 32 km/h');
  expect(pane().style.transform).toBe(before);
});

test('the trail is a dashed line in the trail color, and it updates and goes away with the prop', async () => {
  const view = await render(<TestMap markers={[sampleMoving]} trail={sampleTrail} />);
  await ready(1);
  const trail = document.querySelector('.a-map-trail')!;
  expect(trail.tagName).toBe('path');
  expect(getComputedStyle(trail).stroke).toBe(resolve('var(--chart-mark)'));
  expect(getComputedStyle(trail).strokeDasharray).not.toBe('none');
  const d = trail.getAttribute('d');
  await view.rerender(<TestMap markers={[sampleMoving]} trail={sampleTrail.slice(0, 3)} />);
  await expect.poll(() => document.querySelector('.a-map-trail')!.getAttribute('d')).not.toBe(d);
  expect(document.querySelector('.a-map-trail')).toBe(trail);
  await view.rerender(<TestMap markers={[sampleMoving]} />);
  await expect.poll(() => document.querySelector('.a-map-trail')).toBeNull();
});

test('focus on a marker shows its tooltip, and Tab moves on past the map', async () => {
  await render(
    <>
      <TestMap markers={[sampleParked]} />
      <button type="button">After</button>
    </>,
  );
  await ready(1);
  await userEvent.tab();
  expect(document.activeElement).toBe(canvas());
  await userEvent.tab();
  expect(document.activeElement).toBe(markers()[0]);
  await expect.poll(() => document.querySelector('.a-map-tooltip')?.textContent).toBe('White vanParked for 2 hours');
  await userEvent.tab();
  await userEvent.tab();
  await userEvent.tab();
  expect(document.activeElement!.textContent).toBe('After');
});

test('when every tile fails it says so', async () => {
  await render(<TestMap markers={[sampleParked]} tileUrl="data:," />);
  await expect.poll(() => document.querySelector('[role="status"]')?.textContent).toBe('Map tiles could not load.');
});

test('reduce motion stops the pulse', async () => {
  await render(<TestMap markers={[sampleMoving]} />);
  await ready(1);
  const ring = () => getComputedStyle(markers()[0]!, '::before');
  expect(ring().animationIterationCount).toBe('infinite');
  await emulateMedia({ 'prefers-reduced-motion': 'reduce' });
  expect(ring().animationIterationCount).toBe('0');
});

test('the dark appearance filters the tiles', async () => {
  await render(<TestMap markers={[sampleParked]} />);
  await ready(1);
  const tiles = document.querySelector('.a-map-tiles')!;
  expect(getComputedStyle(tiles).filter).toBe('none');
  const meta = document.createElement('meta');
  meta.name = 'color-scheme';
  meta.content = 'dark';
  document.head.append(meta);
  expect(getComputedStyle(tiles).filter).toContain('invert(1)');
});

test('strict mode makes one map, and unmounting removes it', async () => {
  const view = await render(
    <StrictMode>
      <TestMap markers={[sampleParked]} />
    </StrictMode>,
  );
  await ready(1);
  expect(document.querySelectorAll('.leaflet-map-pane')).toHaveLength(1);
  const el = canvas();
  await view.unmount();
  expect(el.querySelector('.leaflet-map-pane')).toBeNull();
});
