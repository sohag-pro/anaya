import { afterEach, expect, test } from 'vitest';
import { countBlurredSurfaces, expectBlurWithinBudget } from './blur-budget';

function mount(...filters: string[]) {
  const root = document.body.appendChild(document.createElement('div'));
  for (const filter of filters) {
    const el = root.appendChild(document.createElement('div'));
    el.className = 'glass';
    el.dataset.material = 'thick';
    el.style.backdropFilter = filter;
  }
  return root;
}

const blurred = (length: number) => Array<string>(length).fill('blur(10px)');

afterEach(() => document.body.replaceChildren());

test('17 blurred surfaces are over the budget, and the error names them', () => {
  const root = mount(...blurred(17));
  expect(() => expectBlurWithinBudget(root)).toThrow("17 / 16. Contributors:\ndiv.glass[data-material='thick']");
});

test('16 blurred surfaces are within the budget', () => {
  const root = mount(...blurred(16));
  expect(() => expectBlurWithinBudget(root)).not.toThrow();
});

test.each([
  ['blur(0px)', 0],
  ['saturate(1.5)', 0],
  ['none', 0],
  ['blur(10px) saturate(1.5)', 1],
  ['saturate(1.5) blur(0.5px)', 1],
])('backdrop-filter: %s counts as %i', (filter, count) => {
  expect(countBlurredSurfaces(mount(filter))).toBe(count);
});
