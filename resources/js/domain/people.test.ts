import { test } from 'node:test';
import assert from 'node:assert/strict';
import { addressText, cadenceLine, dateLine, formatMonthDay, nextDateLine, roleLine } from './people.ts';

test('a cadence says how long until a check-in', () => {
  const now = new Date('2026-12-25T12:00:00Z');
  const due = (days: number) => new Date(now.getTime() + days * 86_400_000).toISOString();
  assert.equal(
    cadenceLine({ state: 'on_track', everyDays: 30, since: '', dueAt: due(12) }, now),
    'Every 30 days · due in 12 days',
  );
  assert.equal(
    cadenceLine({ state: 'overdue', everyDays: 14, since: '', dueAt: due(-1) }, now),
    'Every 2 weeks · overdue by 1 day',
  );
  assert.equal(
    cadenceLine({ state: 'soon', everyDays: 7, since: '', dueAt: due(1) }, now),
    'Every 7 days · due tomorrow',
  );
});

test('dates read in plain words', () => {
  assert.equal(formatMonthDay(3, 1).replace(/\s/g, ' ').length > 0, true);
  assert.match(dateLine('Birthday', 3, 1, 3, 37, 'birthday'), /^Birthday · .+ · in 3 days · turns 37$/);
  assert.match(dateLine('Anniversary', 6, 1, 150, 5, 'anniversary'), /^Anniversary · .+ · 5 years$/);
  assert.match(dateLine(null, 3, 1, 3, 37, 'birthday', 1989), /^.+ 1989 · in 3 days · turns 37$/);
  assert.equal(
    nextDateLine({ kind: 'birthday', label: 'Birthday', on: '2027-01-01', days: 0, turns: 30 }),
    'Birthday · today · turns 30',
  );
});

test('roles and addresses read plainly', () => {
  assert.equal(roleLine('Product lead', 'Example Co'), 'Product lead at Example Co');
  assert.equal(roleLine(null, 'Example Co'), 'Example Co');
  assert.equal(roleLine(null, null), null);
  assert.equal(
    addressText({
      label: null,
      line1: '1 Sample Road',
      line2: null,
      city: 'Springfield',
      region: null,
      postalCode: '12345',
      countryCode: 'US',
    }),
    '1 Sample Road\nSpringfield, 12345\nUS',
  );
});
