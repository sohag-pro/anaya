import { expect } from 'vitest';
import { render } from 'vitest-browser-react';
import { ComponentPage } from '../gallery/ComponentPage';
import { entries } from '../gallery/entries';
import type { PropagationCase } from './propagation.cases';

const rendered = (selector: string) =>
  [...document.querySelectorAll(selector)].filter((el) => el.closest('[data-gallery-render]'));

/** Renders the case's gallery entry, sets the sentinel and checks every match shows it. */
export async function runCase(c: PropagationCase): Promise<void> {
  const entry = entries.find((e) => e.name === c.component);
  expect(entry, `gallery entry ${c.component}`).toBeDefined();
  await render(<ComponentPage entry={entry!} />);
  await c.setup?.();

  const kept = c.unchanged ? rendered(c.unchanged) : [];
  if (c.unchanged) expect(kept.length, `no match for unchanged ${c.unchanged}`).toBeGreaterThan(0);
  const keptBefore = kept.map((el) => c.read(el));

  const matches = rendered(c.select);
  expect(matches.length, `no match for ${c.select}`).toBeGreaterThan(0);
  const before = matches.map((el) => c.read(el));

  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = `@layer themes { :root { ${c.token}: ${c.sentinel}; } }`;
  document.head.append(style);

  for (const el of matches) expect(c.read(el), c.select).toBe(c.expected);
  // A sentinel equal to the natural value proves nothing, so at least one match must have changed.
  expect(
    before.some((value) => value !== c.expected),
    `sentinel ${c.sentinel} changes no match of ${c.select}: it equals the natural value`,
  ).toBe(true);
  kept.forEach((el, index) => expect(c.read(el), `${c.unchanged} must not change`).toBe(keptBefore[index]));
}
