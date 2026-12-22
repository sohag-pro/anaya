import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { emulateMedia, resolve } from '../../../test/css';
import { applySettings } from '../../settings';
import { Surface, materials } from './Surface';
import { surfaceRoot } from './surface-root';

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const table = [
  ['clear', '--material-clear', '--material-filter', '--shadow-float'],
  ['regular', '--material-regular', '--material-filter', '--shadow-glass'],
  ['thick', '--material-thick', '--material-filter-thick', '--shadow-sheet'],
  ['inset', '--material-inset', 'none', 'none'],
  ['solid', '--material-regular-solid', 'none', '--shadow-glass'],
] as const;

function token(name: string): string {
  return name === 'none' ? 'none' : `var(${name})`;
}

test('the option list holds the five materials', () => {
  expect(materials).toEqual(['clear', 'regular', 'thick', 'inset', 'solid']);
  expect(Surface.options).toEqual({ material: materials });
});

test('surfaceRoot joins the surface class and the own class', () => {
  expect(surfaceRoot('thick', 'a-card')).toEqual({ className: 'a-surface a-card', 'data-material': 'thick' });
});

test.each(table)('%s takes its background, filter and shadow from the tokens', async (material, bg, filter, shadow) => {
  await render(<Surface material={material}>Content</Surface>);
  const style = getComputedStyle(find('.a-surface'));
  expect(find('.a-surface').getAttribute('data-material')).toBe(material);
  expect(style.backgroundColor).toBe(resolve(token(bg), 'background-color'));
  expect(style.backdropFilter).toBe(resolve(token(filter), 'backdrop-filter'));
  expect(style.boxShadow).toBe(resolve(token(shadow), 'box-shadow'));
});

test('regular is the default material and as picks the element', async () => {
  await render(<Surface as="section">Content</Surface>);
  expect(find('section.a-surface').getAttribute('data-material')).toBe('regular');
});

test.each(['clear', 'regular', 'thick', 'solid'] as const)('%s has a rim light', async (material) => {
  await render(<Surface material={material}>Content</Surface>);
  const rim = getComputedStyle(find('.a-surface'), '::before');
  expect(rim.content).not.toBe('none');
  expect(rim.maskComposite.split(', ').every((value) => value === 'exclude')).toBe(true);
  expect(rim.position).toBe('absolute');
  expect(rim.pointerEvents).toBe('none');
});

test('inset has no rim light', async () => {
  await render(<Surface material="inset">Content</Surface>);
  const rim = getComputedStyle(find('.a-surface'), '::before');
  expect(['none', 'normal']).toContain(rim.content);
});

test('reduced transparency gives a regular surface the solid background and no blur', async () => {
  applySettings({
    appearance: 'light',
    accent: 'blue',
    textSize: 'default',
    reduceTransparency: true,
    increaseContrast: false,
    reduceMotion: false,
  });
  await render(<Surface>Content</Surface>);
  const style = getComputedStyle(find('.a-surface'));
  expect(style.backgroundColor).toBe(resolve('var(--material-regular-solid)', 'background-color'));
  expect(style.backdropFilter).toBe('none');
});

test('a child reads the inset radius, 22px inside a standalone surface', async () => {
  await render(
    <Surface>
      <div className="a-test-probe" style={{ borderRadius: 'var(--radius-inset)' }}>
        Probe
      </div>
    </Surface>,
  );
  expect(getComputedStyle(find('.a-test-probe')).borderTopLeftRadius).toBe('22px');
});

test('an inset surface inside a container takes the container inset radius', async () => {
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = '@layer components { .a-test-card { --nest-inset: 14px; } }';
  document.head.append(style);
  await render(
    <div className="a-surface a-test-card" data-material="regular">
      <Surface material="inset">
        <div className="a-test-probe" style={{ borderRadius: 'var(--radius-inset)' }}>
          Probe
        </div>
      </Surface>
      <Surface material="regular">Regular</Surface>
    </div>,
  );
  const tile = find('.a-test-card > [data-material="inset"]');
  expect(getComputedStyle(tile).borderTopLeftRadius).toBe('8px');
  expect(getComputedStyle(find('.a-test-probe')).borderTopLeftRadius).toBe('8px');
  expect(getComputedStyle(find('.a-test-card > [data-material="regular"]')).borderTopLeftRadius).toBe('22px');
});

test('a standalone inset surface keeps the surface radius', async () => {
  await render(<Surface material="inset">Content</Surface>);
  expect(getComputedStyle(find('.a-surface')).borderTopLeftRadius).toBe('22px');
});

test('a child of a standalone inset surface reads the inset radius as the surface radius', async () => {
  await render(
    <Surface material="inset">
      <div className="a-test-probe" style={{ borderRadius: 'var(--radius-inset)' }}>
        Probe
      </div>
    </Surface>,
  );
  expect(getComputedStyle(find('.a-test-probe')).borderTopLeftRadius).toBe('22px');
});

test('a container class on the same element does not override the material', async () => {
  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = '@layer components { .a-test { background-color: var(--fill-primary); } }';
  document.head.append(style);
  await render(<div {...surfaceRoot('regular', 'a-test')}>Content</div>);
  expect(getComputedStyle(find('.a-test')).backgroundColor).toBe(
    resolve('var(--material-regular)', 'background-color'),
  );
});

test('forced colors give the surface a visible outline', async () => {
  await emulateMedia({ 'forced-colors': 'active' });
  await render(<Surface>Content</Surface>);
  expect(getComputedStyle(find('.a-surface')).outlineStyle).toBe('solid');
});

test('a bare surface has no padding', async () => {
  await render(<Surface>Content</Surface>);
  expect(getComputedStyle(find('.a-surface')).padding).toBe('0px');
});

test('passes axe', async () => {
  const view = await render(
    <Surface as="article">
      <p>Content</p>
    </Surface>,
  );
  await expectNoAxeViolations(view.container);
});
