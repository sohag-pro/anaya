import { expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { ComponentPage } from '../gallery/ComponentPage';
import { entries } from '../gallery/entries';
import { tokenNames } from './css';
import { cases, notTested } from './propagation.cases';

const tokenFiles = import.meta.glob<string>('../src/tokens/components/*.css', {
  query: '?raw',
  import: 'default',
  eager: true,
});

const rendered = (selector: string) =>
  [...document.querySelectorAll(selector)].filter((el) => el.closest('[data-gallery-render]'));

test('every component token has a propagation case or a stated reason', () => {
  const declared = Object.values(tokenFiles).flatMap(tokenNames);
  const covered = new Set<string>([...cases.map((c) => c.token), ...Object.keys(notTested)]);
  const missing = declared.filter((name) => !covered.has(name));
  expect(missing, 'component tokens without a case').toEqual([]);
  expect(Object.keys(notTested), 'notTested is expected to stay empty').toEqual([]);
});

test.each(cases.map((c) => [`${c.token} on ${c.component}: ${c.select}`, c] as const))('%s', async (_name, c) => {
  const entry = entries.find((e) => e.name === c.component);
  expect(entry, `gallery entry ${c.component}`).toBeDefined();
  await render(<ComponentPage entry={entry!} />);
  await c.setup?.();

  const kept = c.unchanged ? rendered(c.unchanged) : [];
  if (c.unchanged) expect(kept.length, `no match for unchanged ${c.unchanged}`).toBeGreaterThan(0);
  const before = kept.map((el) => c.read(el));

  const style = document.createElement('style');
  style.dataset.test = '';
  style.textContent = `@layer themes { :root { ${c.token}: ${c.sentinel}; } }`;
  document.head.append(style);

  const matches = rendered(c.select);
  expect(matches.length, `no match for ${c.select}`).toBeGreaterThan(0);
  for (const el of matches) expect(c.read(el), c.select).toBe(c.expected);
  kept.forEach((el, index) => expect(c.read(el), `${c.unchanged} must not change`).toBe(before[index]));
});
