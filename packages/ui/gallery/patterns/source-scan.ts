import { expect } from 'vitest';

const allowed = /^(@anaya\/ui|@anaya\/ui\/gallery|react|\.\/[\w-]+|\.\.\/(content|patterns)\/[\w-]+)$/;

/** §6.5: a pattern only composes. It imports no stylesheet or package source, and styles nothing. */
export function expectCompositionOnly(source: string): void {
  const paths = [...source.matchAll(/(?:\bfrom|\bimport)\s*\(?\s*['"]([^'"]+)['"]/g)].map((match) => match[1]!);
  expect(paths.length).toBeGreaterThan(0);
  expect(paths.filter((path) => !allowed.test(path) || path.endsWith('.css'))).toEqual([]);
  expect(source).not.toMatch(/\bclassName\s*=|\bstyle\s*=/);
  // Lower-case JSX tags are DOM elements; the layout components stand in for them.
  // A `<` straight after a name is a type argument, not a tag.
  expect(source).not.toMatch(/(?<![\w$])<[a-z][a-z0-9-]*[\s/>]/);
}
