import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  alertTone,
  appTone,
  formatByteRate,
  formatBytes,
  formatKilobits,
  formatLoad,
  levelTone,
  limits,
  memoryPercent,
  poolTone,
  seriousAlerts,
  stateLabel,
  type Pool,
} from './server.ts';

test('levels turn warning and critical at the limits', () => {
  assert.equal(levelTone(null, limits.cpu), 'neutral');
  assert.equal(levelTone(69.9, limits.cpu), 'success');
  assert.equal(levelTone(70, limits.cpu), 'warning');
  assert.equal(levelTone(90, limits.cpu), 'critical');
  assert.equal(levelTone(46, limits.disk), 'warning');
});

test('pools are critical when unhealthy, else by how full they are', () => {
  const pool: Pool = { name: 'tank', status: 'ONLINE', healthy: true, size: 100, used: 85, free: 15, scan: null };
  assert.equal(poolTone(pool), 'warning');
  assert.equal(poolTone({ ...pool, used: 10 }), 'success');
  assert.equal(poolTone({ ...pool, used: 10, status: 'DEGRADED' }), 'critical');
  assert.equal(poolTone({ ...pool, used: 10, healthy: false }), 'critical');
});

test('memory percent needs a reading', () => {
  assert.equal(memoryPercent({ total: 200, used: 50, arc: null, points: [] }), 25);
  assert.equal(memoryPercent({ total: 200, used: null, arc: null, points: [] }), null);
});

test('alert levels and app states map to tones', () => {
  assert.equal(alertTone('CRITICAL'), 'critical');
  assert.equal(alertTone('WARNING'), 'warning');
  assert.equal(alertTone('INFO'), 'info');
  assert.equal(
    seriousAlerts([
      { level: 'ERROR', text: '', at: null },
      { level: 'INFO', text: '', at: null },
    ]),
    1,
  );
  assert.equal(appTone('RUNNING'), 'success');
  assert.equal(appTone('CRASHED'), 'warning');
  assert.equal(stateLabel('DEPLOYING'), 'Deploying');
});

test('sizes use decimal units and rates switch to megabits', () => {
  assert.equal(formatBytes(4_000_000_000_000), '4 TB');
  assert.equal(formatBytes(1_234_000_000_000), '1.2 TB');
  assert.equal(formatBytes(512_110_190_592), '512 GB');
  assert.equal(formatBytes(900), '900 B');
  assert.equal(formatKilobits(340.4), '340 kb/s');
  assert.equal(formatKilobits(1234), '1.2 Mb/s');
  assert.equal(formatByteRate(125_000), '1 Mb/s');
  assert.equal(formatLoad(4.26), '4.3%');
  assert.equal(formatLoad(42.6), '43%');
});
