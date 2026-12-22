// The library build is what static sketches link (§6.7), so the tests build it and read the file it writes.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dist = join(root, 'packages', 'ui', 'dist');

execFileSync('npm', ['run', 'build:lib', '-w', '@anaya/ui'], { cwd: root, stdio: 'pipe' });

test('dist/anaya-ui.css keeps light-dark() and has no Lightning CSS polyfill variables', () => {
  const css = readFileSync(join(dist, 'anaya-ui.css'), 'utf8');
  assert.ok(css.includes('light-dark('), 'no light-dark()');
  assert.ok(!css.includes('--lightningcss-'), 'it polyfills light-dark()');
  assert.ok(!css.includes('@import'), 'it still has an @import');
});

// The step-2 budget. packages/ui/test/bundle-size.test.ts also checks the gzip size.
test('dist/anaya-ui.css is at most 76 kB (step 2 budget)', () => {
  assert.ok(statSync(join(dist, 'anaya-ui.css')).size <= 76 * 1000);
});

test('dist/sprite.svg sits next to the stylesheet', () => {
  assert.ok(existsSync(join(dist, 'sprite.svg')));
  assert.match(readFileSync(join(dist, 'sprite.svg'), 'utf8'), /id="plus"/);
});

test('package.json exports ./styles.css as the built file', () => {
  const pkg = JSON.parse(readFileSync(join(root, 'packages', 'ui', 'package.json'), 'utf8'));
  assert.equal(pkg.exports['./styles.css'], './dist/anaya-ui.css');
});
