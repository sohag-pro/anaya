import { test } from 'node:test';
import assert from 'node:assert/strict';
import { firstName, greeting, localHour, overviewSubtitle } from './overview.ts';

test('the greeting follows the hour', () => {
  assert.equal(greeting(4), 'Good evening');
  assert.equal(greeting(5), 'Good morning');
  assert.equal(greeting(11), 'Good morning');
  assert.equal(greeting(12), 'Good afternoon');
  assert.equal(greeting(16), 'Good afternoon');
  assert.equal(greeting(17), 'Good evening');
});

test('the hour is read on the owner clock', () => {
  const at = new Date('2026-12-25T02:30:00Z');
  assert.equal(localHour(at, 'UTC'), 2);
  assert.equal(localHour(at, 'Asia/Dhaka'), 8);
});

test('the subtitle counts what waits', () => {
  assert.equal(overviewSubtitle('Friday, 25 December', 0), 'Friday, 25 December · Nothing needs you');
  assert.equal(overviewSubtitle('Friday, 25 December', 1), 'Friday, 25 December · 1 thing needs you');
  assert.equal(overviewSubtitle('Friday, 25 December', 3), 'Friday, 25 December · 3 things need you');
  assert.equal(firstName('  Sam Rivera '), 'Sam');
});
