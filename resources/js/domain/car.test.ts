import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  eventLine,
  formatKm,
  paperLine,
  parseRemind,
  remindLine,
  serviceLine,
  stateLine,
  weekTotals,
  type Paper,
  type Service,
} from './car.ts';

test('a car state reads in plain words', () => {
  assert.equal(stateLine({ source: 'live', state: 'moving', speed: 42 }), 'Moving at 42 km/h');
  assert.equal(stateLine({ source: 'live', state: 'parked', stoppedFor: '2h 5min' }), 'Parked for 2h 5min');
  assert.equal(stateLine({ source: 'banked', state: 'idling' }), 'Idling');
  assert.equal(stateLine({ source: null, state: 'offline' }), 'Offline');
  assert.equal(formatKm(38.08), '38.1 km');
  assert.equal(formatKm(null), 'No reading');
});

const paper = (days: number): Paper => ({
  id: 1,
  kind: 'insurance',
  kindLabel: 'Insurance',
  label: 'Insurance',
  issuedOn: null,
  expiresOn: '2027-01-01',
  days,
  standing: 'fine',
  remindDays: [30, 15, 7, 1],
  automatic: false,
});

test('papers say when they expire and when they remind', () => {
  assert.equal(paperLine(paper(12)), 'Expires in 12 days');
  assert.equal(paperLine(paper(0)), 'Expires today');
  assert.equal(paperLine(paper(-3)), 'Expired 3 days ago');
  assert.equal(remindLine([1, 30, 15, 7]), 'Reminds 30, 15, 7 and 1 days before');
  assert.equal(remindLine([1]), 'Reminds 1 day before');
  assert.deepEqual(parseRemind('7 30, 15;7'), [30, 15, 7]);
  assert.deepEqual(parseRemind('soon'), [30, 15, 7, 1]);
});

const service = (days: number | null, kmLeft: number | null, nextDueKm: number | null = null): Service => ({
  id: 1,
  kind: 'engine_oil',
  kindLabel: 'Engine oil',
  performedOn: '2026-06-01',
  odometerKm: 40000,
  nextDueOn: null,
  nextDueKm,
  days,
  kmLeft,
  standing: 'fine',
  notes: null,
});

test('services say when they fall due by date or distance', () => {
  assert.equal(serviceLine(service(40, 1200)), 'Due in 40 days, 1,200 km to go');
  assert.equal(serviceLine(service(-5, -300)), 'Overdue by 5 days, 300 km over');
  assert.equal(serviceLine(service(null, null, 45000)), 'At 45,000 km');
  assert.equal(serviceLine(service(null, null)), 'No schedule');
});

test('events and the week read in plain words', () => {
  const base = { id: 1, at: '2026-12-24T08:00:00Z', detail: null };
  assert.equal(
    eventLine({ ...base, kind: 'overspeed', label: 'Speeding', speed: 96, zone: null }),
    'Speeding at 96 km/h',
  );
  assert.equal(
    eventLine({ ...base, kind: 'geofence_out', label: 'Left a zone', speed: null, zone: 'Home Base' }),
    'Left Home Base',
  );
  const trip = (day: string, distanceKm: number, topSpeed: number) => ({
    day,
    distanceKm,
    topSpeed,
    engineHours: 1,
    movingSeconds: 0,
    idleSeconds: 0,
    stopSeconds: 0,
  });
  const totals = weekTotals(
    [trip('2026-12-24', 30, 70), trip('2026-12-20', 10, 90), trip('2026-12-10', 100, 120)],
    '2026-12-25',
  );
  assert.deepEqual(totals, { distanceKm: 40, days: 2, topSpeed: 90 });
});
