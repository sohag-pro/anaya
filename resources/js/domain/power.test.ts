import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  enduranceLine,
  formatAmps,
  formatVolts,
  formatWatts,
  outageDetail,
  stateDetail,
  uptimeDetail,
  uptimeTone,
  uptimeValue,
  voltageTone,
} from './power.ts';

const now = new Date('2026-12-25T12:00:00Z');

test('the state says how long it has held', () => {
  assert.equal(stateDetail({ kind: 'online', since: '2026-12-25T09:00:00Z' }, now), 'Steady for 3 h.');
  assert.match(stateDetail({ kind: 'outage', since: '2026-12-25T11:50:00Z' }, now), /^Out for 10 min\./);
  assert.match(stateDetail({ kind: 'offline', since: null }, now), /isn’t necessarily an outage/);
});

test('voltage outside the band is critical', () => {
  const band = { low: 200, high: 250 };
  assert.equal(voltageTone(230, band), 'success');
  assert.equal(voltageTone(195, band), 'critical');
  assert.equal(voltageTone(null, band), 'neutral');
});

test('readings format in their units', () => {
  assert.equal(formatVolts(229.6), '230 V');
  assert.equal(formatWatts(42.4), '42 W');
  assert.equal(formatWatts(1520), '1.52 kW');
  assert.equal(formatAmps(190), '0.19 A');
});

test('uptime windows show outages and short tracking', () => {
  const window = { label: '7 days', pct: 99.95, outages: 2, downSeconds: 300, trackedSeconds: 7200 };
  assert.equal(uptimeValue(window), '99.95%');
  assert.equal(uptimeDetail(window), '2 outages, 5 min out · tracked 2 h');
  assert.equal(uptimeTone(window), 'success');
  assert.equal(uptimeTone({ ...window, pct: 99.7 }), 'success');
  assert.equal(uptimeTone({ ...window, pct: 98 }), 'warning');
  assert.equal(uptimeTone({ ...window, pct: 95 }), 'critical');
  assert.equal(uptimeValue({ ...window, pct: null }), '–');
});

test('endurance warns when runs get shorter', () => {
  assert.match(enduranceLine({ averageSeconds: 500, latestSeconds: 400, samples: 6, trend: 'shorter' }), /wearing out/);
});

test('an outage lists what the battery did', () => {
  assert.equal(
    outageDetail({
      id: 1,
      startedAt: '',
      endedAt: null,
      durationSeconds: 900,
      stableBeforeSeconds: null,
      ipsRuntimeSeconds: 300,
      darkSeconds: 600,
    }),
    'battery held 5 min · dark for 10 min',
  );
});
