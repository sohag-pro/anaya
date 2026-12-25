import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatMs } from './ops.ts';

test('durations read in the largest sensible unit', () => {
  assert.equal(formatMs(850), '850 ms');
  assert.equal(formatMs(4200), '4.2 s');
  assert.equal(formatMs(42000), '42 s');
  assert.equal(formatMs(185000), '3 min 5 s');
});
