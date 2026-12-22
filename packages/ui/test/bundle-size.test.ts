// The CSS budget (§11, performance). It reads the build output, so it runs under `node --test` through
// `npm run size:check`, which builds first. vitest.config.ts leaves it out of the browser tests.
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

// Decimal kilobytes. tools/built-css.test.mjs uses the same unit.
const RAW_CAP = 76 * 1000;
const GZIP_CAP = 15 * 1000;

const dist = join(dirname(fileURLToPath(import.meta.url)), '..', 'dist');

function assertBuilt(path: string) {
  assert.ok(existsSync(path), `${path} is missing. Run 'npm run build -w @anaya/ui' before this test.`);
}

function assertWithinBudget(file: string) {
  assertBuilt(file);
  const css = readFileSync(file);
  const gzip = gzipSync(css).length;
  assert.ok(css.length <= RAW_CAP, `raw size is ${css.length} bytes, over the ${RAW_CAP} byte cap`);
  assert.ok(gzip <= GZIP_CAP, `gzip size is ${gzip} bytes, over the ${GZIP_CAP} byte cap`);
}

test('library anaya-ui.css fits the step-2 budget', () => {
  assertWithinBudget(join(dist, 'anaya-ui.css'));
});

test('gallery index CSS fits the step-2 budget', () => {
  const dir = join(dist, 'gallery', 'assets');
  assertBuilt(dir);
  // Vite puts a content hash in the name.
  const name = readdirSync(dir).find((n) => n.startsWith('index-') && n.endsWith('.css'));
  assert.ok(name, `gallery index CSS not found in ${dir}`);
  assertWithinBudget(join(dir, name));
});
