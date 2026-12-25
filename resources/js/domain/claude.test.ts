import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  forecastText,
  formatUsd,
  levelFor,
  lockedText,
  resetText,
  successText,
  windowTone,
  type LimitWindow,
} from './claude.ts';

const levels = { session: 85, weekly: 95 };
const now = new Date('2027-01-03T10:00:00Z');

function window(kind: LimitWindow['kind'], used: number): LimitWindow {
  return { id: kind, label: kind, kind, used, resetsAt: null, forecast: { state: 'unknown' } };
}

test('a window turns orange at its level and red when used up', () => {
  assert.equal(windowTone(window('session', 40), levels), 'success');
  assert.equal(windowTone(window('session', 85), levels), 'warning');
  assert.equal(windowTone(window('weekly', 90), levels), 'success');
  assert.equal(windowTone(window('weekly', 100), levels), 'critical');
  assert.equal(windowTone(window('spend', 99), levels), 'success');
  assert.equal(levelFor(window('spend', 1), levels), null);
});

test('resets and forecasts read as sentences', () => {
  assert.equal(resetText('2027-01-03T12:05:00Z', now), 'Resets in 2 h 5 min');
  assert.equal(resetText('2027-01-03T09:00:00Z', now), 'Resetting now');
  assert.equal(resetText(null, now), null);
  assert.equal(forecastText({ state: 'maxed' }, now), 'Used up until it resets.');
  assert.equal(
    forecastText({ state: 'hit', eta: '2027-01-03T10:45:00Z', ratePerHour: 9 }, now),
    'At this pace it runs out in 45 min.',
  );
  assert.equal(forecastText({ state: 'safe', atReset: 61.4, ratePerHour: 3 }, now), 'At this pace it ends near 61%.');
  assert.equal(forecastText({ state: 'unknown' }, now), null);
});

test('money, rates and lock times read plainly', () => {
  assert.equal(formatUsd(0), '$0.00');
  assert.equal(formatUsd(1.234), '$1.23');
  assert.equal(formatUsd(0.0042), '$0.0042');
  assert.equal(successText(null), '-');
  assert.equal(successText(0.925), '93%');
  assert.equal(lockedText(45, true), '45 min');
  assert.equal(lockedText(45, false), 'Still locked');
});
