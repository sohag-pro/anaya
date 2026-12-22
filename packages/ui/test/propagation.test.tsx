import { expect, test } from 'vitest';
import { cleanup, render } from 'vitest-browser-react';
import { ComponentPage } from '../gallery/ComponentPage';
import { entries } from '../gallery/entries';
import { tokenNames } from './css';
import { cases, notTested } from './propagation.cases';
import { runCase } from './propagation';

const tokenFiles = import.meta.glob<string>('../src/tokens/components/*.css', {
  query: '?raw',
  import: 'default',
  eager: true,
});

const rendered = (selector: string) =>
  [...document.querySelectorAll(selector)].filter((el) => el.closest('[data-gallery-render]'));

test('every component token has a propagation case or a stated reason', () => {
  for (const [file, css] of Object.entries(tokenFiles)) {
    expect(tokenNames(css).length, `at least one token per file: ${file}`).toBeGreaterThan(0);
  }
  const declared = Object.values(tokenFiles).flatMap(tokenNames);
  const covered = new Set<string>([...cases.map((c) => c.token), ...Object.keys(notTested)]);
  const missing = declared.filter((name) => !covered.has(name));
  expect(missing, 'component tokens without a case').toEqual([]);
  expect(Object.keys(notTested), 'notTested is expected to stay empty').toEqual([]);
});

test.each(cases.map((c) => [`${c.token} on ${c.component}: ${c.select}`, c] as const))('%s', async (_name, c) => {
  await runCase(c);
});

test('the before-and-after guard fails when the sentinel equals the natural value', async () => {
  const c = cases[0]!;
  const entry = entries.find((e) => e.name === c.component)!;
  await render(<ComponentPage entry={entry} />);
  await c.setup?.();
  const natural = c.read(rendered(c.select)[0]!);
  await cleanup();
  const rigged = { ...c, expected: natural, sentinel: natural };
  await expect(runCase(rigged)).rejects.toThrow(/equals the natural value/);
});
