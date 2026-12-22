import { expect, test } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { resolve } from '../../../test/css';
import { Timeline, type TimelineEvent } from './Timeline';

/** The round-1 Recent brief. */
const recent: TimelineEvent[] = [
  { id: 'merge', title: 'PR #880 merged into acme/api', when: '18 min ago', hue: 'purple' },
  { id: 'backup', title: 'Backup finished', when: '23 min ago', hue: 'green' },
  { id: 'review', title: 'Review posted on PR #877', when: '1 hr ago', hue: 'orange' },
  { id: 'power', title: 'Power restored after a 14 min outage', when: 'Saturday' },
];

const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
const centre = (el: Element) => {
  const box = el.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
};

/** Where the rail segment of one marker is drawn, in viewport pixels. */
function segment(marker: HTMLElement) {
  const style = getComputedStyle(marker, '::before');
  const box = marker.getBoundingClientRect();
  const top = box.top + Number.parseFloat(style.top);
  const left = box.left + Number.parseFloat(style.left) + Number.parseFloat(style.marginLeft);
  return { top, bottom: top + Number.parseFloat(style.height), x: left + Number.parseFloat(style.width) / 2 };
}

function expectRailFromFirstDotToLast() {
  const dots = all('.a-timeline .a-dot');
  const segments = all('.a-timeline-marker').map(segment);
  expect(segments[0]!.top).toBeCloseTo(centre(dots[0]!).y, 0);
  expect(segments.at(-1)!.bottom).toBeCloseTo(centre(dots.at(-1)!).y, 0);
  segments.forEach((s, i) => {
    expect(s.x).toBeCloseTo(centre(dots[i]!).x, 0);
    if (i > 0) expect(s.top).toBeCloseTo(segments[i - 1]!.bottom, 0);
  });
}

test('the four Recent events render in order with a dot in each hue, gray by default', async () => {
  await render(<Timeline events={recent} />);
  expect(all('.a-timeline-title').map((el) => el.textContent)).toEqual(recent.map((e) => e.title));
  expect(all('.a-timeline-when').map((el) => el.textContent)).toEqual(['18 min ago', '23 min ago', '1 hr ago', 'Saturday']);
  expect(all('.a-timeline .a-dot').map((el) => el.dataset.hue)).toEqual(['purple', 'green', 'orange', 'gray']);
});

test('the rail reaches from the first dot to the last', async () => {
  await render(<Timeline events={recent} />);
  expectRailFromFirstDotToLast();
  const rail = getComputedStyle(all('.a-timeline-marker')[0]!, '::before');
  expect(rail.borderLeftWidth).toBe('2px');
  expect(rail.borderLeftColor).toBe(resolve('var(--separator)', 'color'));
});

test('the rail still meets the dot centres when a title wraps on a narrow screen', async () => {
  await page.viewport(390, 844);
  const long = 'Power restored after a 14 min outage, and every backup job that waited for it has now finished';
  await render(<Timeline events={[{ id: 'long', title: long, when: 'Saturday' }, ...recent]} />);
  const [first, second] = all('.a-timeline-title') as [HTMLElement, HTMLElement];
  expect(first.getBoundingClientRect().height).toBeGreaterThan(second.getBoundingClientRect().height);
  expectRailFromFirstDotToLast();
  await page.viewport(1280, 800);
});

test('a single event has no rail', async () => {
  await render(<Timeline events={recent.slice(0, 1)} />);
  expect(getComputedStyle(all('.a-timeline-marker')[0]!, '::before').content).toBe('none');
});

test('the dot is 10 pixels', async () => {
  await render(<Timeline events={recent} />);
  expect(getComputedStyle(all('.a-timeline .a-dot')[0]!).width).toBe('10px');
});

test('each "when" uses secondary text', async () => {
  await render(<Timeline events={recent} />);
  const secondary = resolve('var(--text-secondary)', 'color');
  const whens = all('.a-timeline-when');
  expect(whens).toHaveLength(4);
  for (const when of whens) expect(getComputedStyle(when).color).toBe(secondary);
});

test('the list is an ordered list and axe finds no violations', async () => {
  const view = await render(<Timeline events={recent} />);
  expect(all('.a-timeline')[0]!.tagName).toBe('OL');
  expect(all('.a-timeline')[0]!.getAttribute('role')).toBe('list');
  expect(all('.a-timeline > li')).toHaveLength(4);
  await expectNoAxeViolations(view.container);
});
