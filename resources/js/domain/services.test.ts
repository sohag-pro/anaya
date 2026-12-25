import assert from 'node:assert/strict';
import { test } from 'node:test';
import { dayTone, groupByDomain, matches, type Monitor } from './services.ts';
import { formatDuration, formatPercent } from '../lib/format.ts';

const monitor = (id: number, domain: string, state: Monitor['state'], name = `m${id}`): Monitor => ({
  id,
  name,
  state,
  status: null,
  target: `https://${name}.${domain}/health`,
  domain,
  interval: null,
  downSince: null,
  statusSince: null,
  uptime24h: 100,
});

test('domains with outages come first, and the worst monitor leads each domain', () => {
  const groups = groupByDomain([
    monitor(1, 'big.example', 'online', 'a'),
    monitor(2, 'big.example', 'online', 'b'),
    monitor(3, 'small.example', 'online', 'c'),
    monitor(4, 'broken.example', 'online', 'd'),
    monitor(5, 'broken.example', 'offline', 'e'),
  ]);
  assert.deepEqual(
    groups.map((group) => group.domain),
    ['broken.example', 'big.example', 'small.example'],
  );
  assert.equal(groups[0]!.monitors[0]!.name, 'e');
});

test('search matches the name or the address', () => {
  const web = monitor(1, 'example.com', 'online', 'web');
  assert.ok(matches(web, 'WEB'));
  assert.ok(matches(web, 'example.com/health'));
  assert.ok(!matches(web, 'api'));
});

test('days on the strip take their tone from uptime', () => {
  const day = (pct: number | null, offline = false) => ({
    date: '2027-01-10',
    pct,
    outages: 0,
    downSeconds: 0,
    offline,
  });
  assert.equal(dayTone(day(null)), 'none');
  assert.equal(dayTone(day(100)), 'success');
  assert.equal(dayTone(day(99.5)), 'warning');
  assert.equal(dayTone(day(99.95, true)), 'critical');
  assert.equal(dayTone(day(90)), 'critical');
});

test('durations and percentages read short', () => {
  assert.equal(formatDuration(42), '42 s');
  assert.equal(formatDuration(12 * 60), '12 min');
  assert.equal(formatDuration(3 * 3600 + 5 * 60), '3 h 5 min');
  assert.equal(formatDuration(2 * 86400 + 4 * 3600), '2 d 4 h');
  assert.equal(formatPercent(99.98), '99.98%');
  assert.equal(formatPercent(100), '100%');
  assert.equal(formatPercent(99.9), '99.9%');
});
