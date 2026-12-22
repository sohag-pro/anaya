import { expect, test, vi } from 'vitest';
import { page, userEvent } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, emulateTouch, resolve } from '../../../test/css';
import { applySettings } from '../../settings';
import { combinations } from '../../gallery';
import { Row } from '../../layout/Row';
import { Button, buttonOptions } from './Button';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

function settings(textSize: 'smaller' | 'default' | 'largest') {
  applySettings({
    appearance: 'light',
    accent: 'blue',
    textSize,
    reduceTransparency: false,
    increaseContrast: false,
    reduceMotion: false,
  });
}

test('the option lists hold the variants, sizes and tones', () => {
  expect(buttonOptions).toEqual({
    variant: ['primary', 'tinted', 'secondary', 'plain', 'glass'],
    size: ['sm', 'md', 'lg'],
    tone: ['accent', 'critical'],
  });
  expect(Button.options).toBe(buttonOptions);
});

test('a button without props is a secondary, medium, accent button', async () => {
  await render(<Button>Later</Button>);
  const el = find('button.a-button');
  expect(el.dataset.variant).toBe('secondary');
  expect(el.dataset.size).toBe('md');
  expect(el.dataset.tone).toBe('accent');
  expect(el.hasAttribute('data-icon-only')).toBe(false);
});

// [background, color, box-shadow] as token expressions
type Paint = readonly [string, string, string];
const accentInk = 'var(--accent-ink)';
const criticalInk = 'var(--tone-critical-ink)';
const paints: Record<string, Paint> = {
  'primary/accent': ['var(--accent-solid)', 'var(--accent-on)', 'var(--shadow-solid)'],
  'primary/critical': ['var(--tone-critical-solid)', 'var(--text-on-solid)', 'var(--shadow-solid-critical)'],
  'tinted/accent': ['var(--accent-tint)', accentInk, 'none'],
  'tinted/critical': ['var(--tone-critical-tint)', criticalInk, 'none'],
  'secondary/accent': ['var(--material-inset)', 'var(--text-primary)', 'var(--shadow-control)'],
  'secondary/critical': ['var(--material-inset)', criticalInk, 'var(--shadow-control)'],
  'plain/accent': ['transparent', accentInk, 'none'],
  'plain/critical': ['transparent', criticalInk, 'none'],
  'glass/accent': ['var(--material-clear)', 'var(--text-primary)', 'var(--shadow-float)'],
  'glass/critical': ['var(--material-clear)', criticalInk, 'var(--shadow-float)'],
};

test.each(combinations({ variant: buttonOptions.variant, tone: buttonOptions.tone }))(
  '$variant/$tone paints its resolved tokens',
  async ({ variant, tone }) => {
    await render(
      <Button variant={variant} tone={tone}>
        Approve and start
      </Button>,
    );
    const [bg, fg, shadow] = paints[`${variant}/${tone}`]!;
    const style = getComputedStyle(find('.a-button'));
    expect(style.backgroundColor).toBe(resolve(bg, 'background-color'));
    expect(style.color).toBe(resolve(fg));
    expect(style.boxShadow).toBe(resolve(shadow, 'box-shadow'));
  },
);

test('primary on white is the solid blue', async () => {
  await render(<Button variant="primary">Approve and start</Button>);
  expect(getComputedStyle(find('.a-button')).backgroundColor).toBe('rgb(0, 111, 243)');
});

test('glass takes its blur from Surface clear', async () => {
  await render(<Button variant="glass">Approve and start</Button>);
  const el = find('.a-button');
  expect(el.classList.contains('a-surface')).toBe(true);
  expect(el.dataset.material).toBe('clear');
  expect(getComputedStyle(el).backdropFilter).toBe(resolve('var(--material-filter)', 'backdrop-filter'));
});

test('a button is a capsule, 28px tall at 1280 and 36px at 390', async () => {
  await render(<Button>Later</Button>);
  const el = find('.a-button');
  expect(getComputedStyle(el).borderRadius).toBe('9999px');
  expect(el.getBoundingClientRect().height).toBe(28);
  await page.viewport(390, 844);
  expect(el.getBoundingClientRect().height).toBe(36);
});

test('hover adds a wash layer on top of the background', async () => {
  await render(<Button variant="primary">Approve and start</Button>);
  const el = find('.a-button');
  expect(getComputedStyle(el).backgroundImage).toBe('none');
  await userEvent.hover(el);
  await expect.poll(() => getComputedStyle(el).backgroundImage).toBe(resolve('var(--hover-layer)', 'background-image'));
});

test('an icon-only button is square, names itself and shows a 15px icon', async () => {
  await render(<Button icon="plus" label="New task" />);
  const el = find('.a-button');
  expect(el.getAttribute('aria-label')).toBe('New task');
  expect(el.hasAttribute('data-icon-only')).toBe(true);
  expect(el.querySelector('.a-button-label')).toBeNull();
  const box = el.getBoundingClientRect();
  expect(box.width).toBe(box.height);
  expect(el.querySelector('svg')!.getBoundingClientRect().width).toBe(15);
});

test('an empty label is a type error and warns in dev', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  try {
    // @ts-expect-error the empty string literal is rejected at compile time
    const literal = <Button icon="plus" label="" />;
    expect(literal).toBeTruthy();
    warn.mockClear();
    await render(<Button icon="plus" label={'' as string} />);
    expect(warn).toHaveBeenCalledTimes(1);
    expect(String(warn.mock.calls[0]![0])).toMatch(/label must not be empty/);
  } finally {
    warn.mockRestore();
  }
});

test('a button with an icon puts it before the label', async () => {
  await render(<Button icon="check">Approve</Button>);
  const el = find('.a-button');
  expect(el.hasAttribute('data-icon-only')).toBe(false);
  expect(el.firstElementChild!.tagName.toLowerCase()).toBe('svg');
  expect(find('.a-button-label').textContent).toBe('Approve');
});

test('Tab shows the focus ring, and Enter and Space each press once', async () => {
  const onPress = vi.fn();
  await render(<Button onPress={onPress}>Approve</Button>);
  await userEvent.tab();
  const el = find('.a-button');
  expect(el.hasAttribute('data-focus-visible')).toBe(true);
  const style = getComputedStyle(el);
  expect(style.outlineStyle).toBe('solid');
  expect(style.outlineWidth).toBe('3px');
  expect(style.outlineColor).toBe(resolve('var(--accent-ink)'));
  await userEvent.keyboard('{Enter}');
  expect(onPress).toHaveBeenCalledTimes(1);
  await userEvent.keyboard(' ');
  expect(onPress).toHaveBeenCalledTimes(2);
});

test('while Space is held the button is pressed and scaled, and releasing presses it', async () => {
  const onPress = vi.fn();
  await render(<Button onPress={onPress}>Approve</Button>);
  await userEvent.tab();
  await userEvent.keyboard('{Space>}');
  const el = find('.a-button');
  expect(el.hasAttribute('data-pressed')).toBe(true);
  await expect.poll(() => getComputedStyle(el).scale).toBe('0.97');
  expect(onPress).not.toHaveBeenCalled();
  await userEvent.keyboard('{/Space}');
  expect(onPress).toHaveBeenCalledTimes(1);
});

test('a disabled button is dimmed and does not press', async () => {
  const onPress = vi.fn();
  await render(
    <Button isDisabled onPress={onPress}>
      Approve
    </Button>,
  );
  const el = find('.a-button');
  expect(el.hasAttribute('data-disabled')).toBe(true);
  expect(getComputedStyle(el).opacity).toBe('0.4');
  await userEvent.click(el, { force: true }).catch(() => undefined);
  expect(onPress).not.toHaveBeenCalled();
});

test('at the largest text size a medium button is 35px tall and holds its label', async () => {
  settings('largest');
  await render(<Button>Approve and start</Button>);
  const button = find('.a-button').getBoundingClientRect();
  const label = find('.a-button-label').getBoundingClientRect();
  expect(button.height).toBe(35);
  expect(label.top).toBeGreaterThanOrEqual(button.top);
  expect(label.bottom).toBeLessThanOrEqual(button.bottom);
  expect(label.left).toBeGreaterThanOrEqual(button.left);
  expect(label.right).toBeLessThanOrEqual(button.right);
});

/**
 * Whether a pointer `distance` px out from the middle of each edge lands on `el`. Chromium hit-tests a point as
 * the 1px square below and right of it, so above and left of a box a point lands up to 1px early. The misses
 * below are checked 1.25px past the hit area for that reason.
 */
function hitsBeyond(el: HTMLElement, distance: number): Record<'top' | 'bottom' | 'left' | 'right', boolean> {
  const box = el.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const lands = (px: number, py: number) => document.elementFromPoint(px, py) === el;
  return {
    top: lands(x, box.top - distance),
    bottom: lands(x, box.bottom + distance),
    left: lands(box.left - distance, y),
    right: lands(box.right + distance, y),
  };
}

const everyEdge = { top: true, bottom: true, left: true, right: true };
const noEdge = { top: false, bottom: false, left: false, right: false };

test('at the smaller text size a small button is 22.5px tall and its hit area still reaches 24px', async () => {
  settings('smaller');
  await render(
    <div style={{ padding: '16px' }}>
      <Button size="sm">Later</Button>
    </div>,
  );
  const el = find('.a-button');
  expect(el.getBoundingClientRect().height).toBe(22.5);
  const hit = getComputedStyle(el, '::after');
  expect(hit.top).toBe('-0.75px');
  expect(el.getBoundingClientRect().height - 2 * Number.parseFloat(hit.top)).toBe(24);
  // The hit area reaches 0.75px past each edge.
  expect(hitsBeyond(el, 0.5)).toEqual(everyEdge);
  expect(hitsBeyond(el, 2)).toEqual(noEdge);
});

test('on a compact screen a small button is 32px tall and its hit area is 44px', async () => {
  await page.viewport(390, 844);
  await render(
    <div style={{ padding: '16px' }}>
      <Button size="sm">Later</Button>
    </div>,
  );
  const el = find('.a-button');
  expect(el.getBoundingClientRect().height).toBe(32);
  const hit = getComputedStyle(el, '::after');
  expect(hit.top).toBe('-6px');
  expect(el.getBoundingClientRect().height - 2 * Number.parseFloat(hit.top)).toBe(44);
  // The hit area reaches 6px past each edge.
  expect(hitsBeyond(el, 5.5)).toEqual(everyEdge);
  expect(hitsBeyond(el, 7.25)).toEqual(noEdge);
});

/** The element at the middle of `a`'s block axis, `dx` px right of `a`'s inline end edge (negative: inside). */
function neighbourHits(first: HTMLElement, second: HTMLElement): readonly [Element | null, Element | null] {
  const a = first.getBoundingClientRect();
  const b = second.getBoundingClientRect();
  return [
    document.elementFromPoint(a.right + 0.5, a.top + a.height / 2),
    document.elementFromPoint(b.left - 0.5, b.top + b.height / 2),
  ];
}

test('neighbouring small buttons in a controls row do not share hit area on a compact screen', async () => {
  await page.viewport(390, 844);
  await render(
    <Row controls gap="xs">
      <Button size="sm">Later</Button>
      <Button size="sm">Review</Button>
    </Row>,
  );
  const [first, second] = [...document.querySelectorAll<HTMLElement>('.a-button')] as [HTMLElement, HTMLElement];
  // The row lifts the gap to the small step.
  expect(second.getBoundingClientRect().left - first.getBoundingClientRect().right).toBe(8);
  const [nearFirst, nearSecond] = neighbourHits(first, second);
  expect(nearFirst).toBe(first);
  expect(nearSecond).toBe(second);
  // The block axis keeps the full 44px target.
  expect(getComputedStyle(first, '::after').top).toBe('-6px');
});

test('neighbouring small buttons in a controls row do not share hit area under a coarse pointer', async () => {
  await page.viewport(1280, 800);
  await emulateTouch(true);
  await render(
    <Row controls gap="xs">
      <Button size="sm">Later</Button>
      <Button size="sm">Review</Button>
    </Row>,
  );
  const [first, second] = [...document.querySelectorAll<HTMLElement>('.a-button')] as [HTMLElement, HTMLElement];
  const [nearFirst, nearSecond] = neighbourHits(first, second);
  expect(nearFirst).toBe(first);
  expect(nearSecond).toBe(second);
});

test('outside a controls row the hit area keeps its full inline reach', async () => {
  await page.viewport(390, 844);
  await render(
    <div style={{ padding: '16px' }}>
      <Button size="sm">Later</Button>
    </div>,
  );
  const hit = getComputedStyle(find('.a-button'), '::after');
  expect(hit.left).toBe('-6px');
  expect(hit.right).toBe('-6px');
});

test('a long unbroken label is cut with an ellipsis inside the parent width', async () => {
  await render(
    <div style={{ inlineSize: '240px' }}>
      <Button>{'A'.repeat(120)}</Button>
    </div>,
  );
  expect(find('.a-button').getBoundingClientRect().width).toBeLessThanOrEqual(240);
  const label = getComputedStyle(find('.a-button-label'));
  expect(label.textOverflow).toBe('ellipsis');
  expect(label.whiteSpace).toBe('nowrap');
});

test('in right-to-left text the icon sits right of the label', async () => {
  await render(
    <div dir="rtl">
      <Button icon="check">Approve</Button>
    </div>,
  );
  const icon = find('.a-button svg').getBoundingClientRect();
  const label = find('.a-button-label').getBoundingClientRect();
  expect(icon.left).toBeGreaterThanOrEqual(label.right);
});

test.each(buttonOptions.variant)('forced colors give a %s button a visible outline', async (variant) => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Button variant={variant}>Approve</Button>);
  expect(getComputedStyle(find('.a-button')).outlineStyle).toBe('solid');
});

test('a focused glass button keeps its 3px focus ring under forced colors', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Button variant="glass">Approve</Button>);
  await userEvent.tab();
  const el = find('.a-button');
  expect(el.hasAttribute('data-focus-visible')).toBe(true);
  expect(getComputedStyle(el).outlineWidth).toBe('3px');
});

test('every combination passes axe', async () => {
  const view = await render(
    <div>
      {combinations(buttonOptions).map(({ variant, size, tone }) => (
        <Button key={`${variant}-${size}-${tone}`} variant={variant} size={size} tone={tone}>
          Approve and start
        </Button>
      ))}
    </div>,
  );
  await expectNoAxeViolations(view.container);
});

test('the icon-only form passes axe', async () => {
  const view = await render(<Button icon="plus" label="New task" />);
  await expectNoAxeViolations(view.container);
});

test('an icon-only button stays a circle beside a long truncating sibling in a narrow flex row', async () => {
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent =
    '[data-row] { display: flex; align-items: center; inline-size: 200px; } [data-grow] { min-inline-size: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }';
  document.head.append(style);
  await render(
    <div data-row>
      <span data-grow>{'A long title that has to be cut short to fit the row '.repeat(4)}</span>
      <Button icon="plus" label="New task" />
    </div>,
  );
  const box = find('.a-button').getBoundingClientRect();
  expect(box.height).toBe(28);
  expect(box.width).toBe(box.height);
});
