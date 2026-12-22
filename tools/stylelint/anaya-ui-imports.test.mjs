import { test } from 'node:test';
import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { relative } from 'node:path';

const SRC = 'packages/ui/src';
const ENTRY = `${SRC}/anaya-ui.css`;

// Every stylesheet must be imported by the entry; one that is not sits outside every layer (§6.4).
export function unimportedStylesheets(entryCss, files) {
  const imported = new Set([...entryCss.matchAll(/@import\s+"\.\/([^"]+)"/g)].map((m) => `${SRC}/${m[1]}`));
  return files.filter((f) => f !== ENTRY && !imported.has(f));
}

test('every .css file under packages/ui/src is imported by anaya-ui.css', () => {
  const files = globSync(`${SRC}/**/*.css`).map((f) => relative('.', f));
  assert.deepEqual(unimportedStylesheets(readFileSync(ENTRY, 'utf8'), files), []);
});

test('the coverage check reports a stylesheet the entry does not import', () => {
  const entry = '@import "./tokens/system.css" layer(tokens);';
  const files = [ENTRY, `${SRC}/tokens/system.css`, `${SRC}/components/X/x.css`];
  assert.deepEqual(unimportedStylesheets(entry, files), [`${SRC}/components/X/x.css`]);
});
