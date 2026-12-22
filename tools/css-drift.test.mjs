import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const script = 'packages/ui/scripts/check-css-drift.mjs';
const themes = 'packages/ui/src/tokens/themes';

const run = (dir) =>
  spawnSync(process.execPath, [script], { encoding: 'utf8', env: { ...process.env, CSS_DRIFT_DIR: dir ?? '' } });

test('the real theme copies are in lockstep', () => {
  const result = spawnSync(process.execPath, [script], { encoding: 'utf8' });
  assert.equal(result.status, 0, result.stderr);
});

function mutated(file, from, to) {
  const dir = mkdtempSync(join(tmpdir(), 'css-drift-'));
  cpSync(themes, dir, { recursive: true });
  const text = readFileSync(join(dir, file), 'utf8');
  assert.ok(text.includes(from), `${from} appears in ${file}`);
  writeFileSync(join(dir, file), text.replace(from, to));
  return dir;
}

test('a value changed in the attribute rule only fails and names the token', () => {
  const result = run(mutated('contrast.css', '#6e6e73', '#6e6e74'));
  assert.equal(result.status, 1);
  assert.match(result.stderr, /--field-border/);
});

test('a value flipped in the @supports copy of transparency.css fails', () => {
  const dir = mutated('transparency.css', '@supports', '@supports');
  const file = join(dir, 'transparency.css');
  const text = readFileSync(file, 'utf8');
  const index = text.lastIndexOf('var(--material-clear-solid)');
  writeFileSync(file, `${text.slice(0, index)}var(--material-clear-solid-x)${text.slice(index + 'var(--material-clear-solid)'.length)}`);
  const result = run(dir);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /--material-clear/);
});

test('a token dropped from the attribute rule fails', () => {
  const result = run(mutated('motion.css', '  --press-scale: 1;\n', ''));
  assert.equal(result.status, 1);
  assert.match(result.stderr, /--press-scale/);
});
