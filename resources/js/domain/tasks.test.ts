import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bucketOf, groupActive, type Task } from './tasks.ts';
import { formatDue } from '../lib/format.ts';

const task = (id: number, dueAt: string | null): Task => ({
  id,
  title: `Task ${id}`,
  notes: null,
  dueAt,
  priority: 'p2',
  status: 'todo',
  source: 'manual',
  completedAt: null,
  createdAt: '2026-12-01T00:00:00Z',
});

// Saturday 26 December 2026, 22:30 in Dhaka (UTC+6), 16:30 UTC.
const now = new Date('2026-12-26T16:30:00Z');

test('buckets follow the calendar in the owner timezone, not UTC', () => {
  // 01:00 Sunday in Dhaka, still Saturday in UTC.
  assert.equal(bucketOf(task(1, '2026-12-26T19:00:00Z'), now, 'Asia/Dhaka'), 'tomorrow');
  assert.equal(bucketOf(task(1, '2026-12-26T19:00:00Z'), now, 'UTC'), 'today');
  assert.equal(bucketOf(task(1, '2026-12-26T16:00:00Z'), now, 'Asia/Dhaka'), 'overdue');
  assert.equal(bucketOf(task(1, '2026-12-30T10:00:00Z'), now, 'Asia/Dhaka'), 'week');
  assert.equal(bucketOf(task(1, '2027-01-09T10:00:00Z'), now, 'Asia/Dhaka'), 'later');
  assert.equal(bucketOf(task(1, null), now, 'Asia/Dhaka'), 'none');
});

test('groups keep their order and leave out empty ones', () => {
  const groups = groupActive(
    [task(1, '2026-12-26T10:00:00Z'), task(2, null), task(3, '2026-12-26T17:00:00Z'), task(4, '2026-12-26T12:00:00Z')],
    now,
    'Asia/Dhaka',
  );
  assert.deepEqual(
    groups.map((group) => [group.bucket, group.tasks.map((t) => t.id)]),
    [
      ['overdue', [1, 4]],
      ['today', [3]],
      ['none', [2]],
    ],
  );
});

test('due dates read as today, tomorrow or a date', () => {
  assert.match(formatDue('2026-12-26T17:00:00Z', 'Asia/Dhaka', now), /^Today, /);
  assert.match(formatDue('2026-12-27T03:00:00Z', 'Asia/Dhaka', now), /^Tomorrow, /);
  assert.match(formatDue('2026-12-25T03:00:00Z', 'Asia/Dhaka', now), /^Yesterday, /);
  assert.doesNotMatch(formatDue('2027-01-04T03:00:00Z', 'Asia/Dhaka', now), /^(Today|Tomorrow)/);
  assert.match(formatDue('2027-01-04T03:00:00Z', 'Asia/Dhaka', now), /2027/);
});

test('due presets land on the owner clock', async () => {
  const { presetDue } = await import('./tasks.ts');
  // Saturday 22:30 in Dhaka: the evening has started, so three hours on, rounded to the hour.
  assert.equal(presetDue('evening', 'Asia/Dhaka', now), '2026-12-26T19:00:00.000Z');
  assert.equal(presetDue('tomorrow', 'Asia/Dhaka', now), '2026-12-27T03:00:00.000Z');
  assert.equal(presetDue('next_week', 'Asia/Dhaka', now), '2026-12-28T03:00:00.000Z');
  assert.equal(presetDue('none', 'Asia/Dhaka', now), null);
  // 10:00 UTC on a Monday: this evening is 18:00, next week is the following Monday.
  const monday = new Date('2026-12-28T10:00:00Z');
  assert.equal(presetDue('evening', 'UTC', monday), '2026-12-28T18:00:00.000Z');
  assert.equal(presetDue('next_week', 'UTC', monday), '2027-01-04T09:00:00.000Z');
});
