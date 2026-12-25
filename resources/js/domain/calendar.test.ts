import { test } from 'node:test';
import assert from 'node:assert/strict';
import { byDay, dayMark, timeLine, type CalendarItem } from './calendar.ts';

const item = (over: Partial<CalendarItem>): CalendarItem => ({
  key: 'k',
  kind: 'event',
  id: 1,
  title: 'Standup',
  at: '2026-12-25T09:30:00Z',
  day: '2026-12-25',
  endsAt: null,
  allDay: false,
  location: null,
  source: null,
  done: false,
  ...over,
});

test('items group by their local day', () => {
  const days = byDay([item({ day: '2026-12-25' }), item({ day: '2026-12-26' }), item({ day: '2026-12-25' })]);
  assert.equal(days.get('2026-12-25')?.length, 2);
  assert.equal(days.get('2026-12-26')?.length, 1);
});

test('a day mark counts open items, deadlines first', () => {
  const mark = dayMark([
    item({ kind: 'event' }),
    item({ kind: 'deadline' }),
    item({ kind: 'task' }),
    item({ kind: 'task', done: true }),
  ]);
  assert.deepEqual(mark.tones, ['critical', 'warning', 'info']);
  assert.equal(mark.label, '1 deadline, 1 task, 1 event');
});

test('times read in the owner zone', () => {
  assert.equal(timeLine(item({ allDay: true }), 'UTC'), 'All day');
  assert.match(timeLine(item({}), 'UTC'), /9:30/);
  assert.match(timeLine(item({ kind: 'deadline' }), 'UTC'), /^Due /);
  assert.match(timeLine(item({ endsAt: '2026-12-25T10:15:00Z' }), 'UTC'), / to /);
});
