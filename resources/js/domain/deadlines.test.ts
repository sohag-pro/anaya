import assert from 'node:assert/strict';
import { test } from 'node:test';
import { countdown, splitUpcoming, urgencyTone, type Deadline } from './deadlines.ts';

const now = new Date('2027-01-10T12:00:00Z');
const at = (minutes: number) => new Date(now.getTime() + minutes * 60_000).toISOString();

test('the countdown shows the two largest units', () => {
  assert.equal(countdown(at(3 * 1440 + 4 * 60 + 30), now), '3d 4h');
  assert.equal(countdown(at(2 * 1440), now), '2d');
  assert.equal(countdown(at(5 * 60 + 12), now), '5h 12m');
  assert.equal(countdown(at(60), now), '1h');
  assert.equal(countdown(at(12), now), '12m');
  assert.equal(countdown(at(0.5), now), 'under 1m');
  assert.equal(countdown(at(-5), now), 'passed');
});

test('urgency turns warning inside a day and critical inside two hours', () => {
  assert.equal(urgencyTone(at(25 * 60), now), 'neutral');
  assert.equal(urgencyTone(at(23 * 60), now), 'warning');
  assert.equal(urgencyTone(at(119), now), 'critical');
  assert.equal(urgencyTone(at(-1), now), 'critical');
});

test('upcoming deadlines split by whether they get reminders', () => {
  const deadline = (id: number, tracked: boolean): Deadline => ({
    id,
    summary: `Event ${id}`,
    location: null,
    course: null,
    dueAt: at(id * 60),
    allDay: false,
    tracked,
    matched: tracked,
    override: null,
  });
  const { tracked, untracked } = splitUpcoming([deadline(1, true), deadline(2, false), deadline(3, true)]);
  assert.deepEqual(
    tracked.map((item) => item.id),
    [1, 3],
  );
  assert.deepEqual(
    untracked.map((item) => item.id),
    [2],
  );
});
