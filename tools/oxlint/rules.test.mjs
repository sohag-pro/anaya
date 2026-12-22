import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

function lint(file) {
  let stdout;
  try {
    stdout = execFileSync('npx', ['oxlint', '-c', '.oxlintrc.json', '--format', 'json', file], { encoding: 'utf8' });
  } catch (error) {
    stdout = error.stdout;
  }
  return JSON.parse(stdout).diagnostics;
}

const forbidden = 'tools/oxlint/fixtures/forbidden.tsx';
const lines = readFileSync(forbidden, 'utf8').split('\n');
const lineOf = (needle) => {
  const index = lines.findIndex((l) => l.includes(needle));
  assert.notEqual(index, -1, `fixture has no line with ${needle}`);
  return index + 1;
};

const expected = [
  ['className="x" />\n', 'react(forbid-dom-props)', '<div className'],
  ['', 'react(forbid-dom-props)', '<div style'],
  ['', 'react(forbid-component-props)', '<Thing className'],
  ...['button', 'input', 'select', 'textarea', 'dialog', 'svg'].map((el) => ['', 'react(forbid-elements)', `<${el} />`]),
  ['', 'eslint(no-restricted-imports)', "from 'react-aria-components'"],
  ['', 'eslint(no-restricted-imports)', "from '@anaya/ui/src/components/Button/Button'"],
  ['', 'eslint(no-restricted-imports)', "from '@anaya/ui/some-deep/thing'"],
  ['', 'eslint(no-restricted-imports)', "from '@anaya/ui/src/anywhere'"],
  ['', 'eslint(no-restricted-imports)', "from '../../packages/ui/src/index'"],
];

test('forbidden.tsx carries every expected diagnostic', () => {
  const diagnostics = lint(forbidden);
  for (const [, code, needle] of expected) {
    const line = lineOf(needle);
    const hit = diagnostics.some((d) => d.code === code && d.labels.some((l) => l.span.line === line));
    assert.ok(hit, `${code} missing on line ${line} (${needle}); got ${JSON.stringify(diagnostics.map((d) => [d.code, d.labels[0]?.span.line]))}`);
  }
});

test('allowed.tsx has no diagnostics', () => {
  const diagnostics = lint('tools/oxlint/fixtures/allowed.tsx');
  assert.deepEqual(diagnostics.map((d) => [d.code, d.message]), []);
});
