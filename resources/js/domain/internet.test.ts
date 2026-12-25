import { test } from 'node:test';
import assert from 'node:assert/strict';
import { filterDevices, speedCap, speedLine, uplinkDayTone, type Device } from './internet.ts';

const device = (overrides: Partial<Device>): Device => ({
  id: 1,
  name: 'Phone',
  label: null,
  host: 'phone',
  vendor: 'Apple',
  ip: '192.168.88.10',
  mac: 'AA:00:00:00:00:01',
  port: null,
  status: 'new',
  online: true,
  firstSeenAt: '2026-12-01T00:00:00Z',
  lastSeenAt: '2026-12-01T00:00:00Z',
  speedDownKbps: null,
  speedUpKbps: null,
  ...overrides,
});

test('devices filter by status and search across names and addresses', () => {
  const list = [device({ id: 1 }), device({ id: 2, name: 'TV', vendor: 'LG', status: 'known', ip: '192.168.88.20' })];
  assert.deepEqual(
    filterDevices(list, 'all', '').map((d) => d.id),
    [1, 2],
  );
  assert.deepEqual(
    filterDevices(list, 'known', '').map((d) => d.id),
    [2],
  );
  assert.deepEqual(
    filterDevices(list, 'all', 'lg').map((d) => d.id),
    [2],
  );
  assert.deepEqual(
    filterDevices(list, 'all', '88.10').map((d) => d.id),
    [1],
  );
  assert.deepEqual(
    filterDevices(list, 'all', 'aa:00').map((d) => d.id),
    [1, 2],
  );
});

test('speed caps read in megabits', () => {
  assert.equal(speedCap({ speedDownKbps: 5120, speedUpKbps: 5120 }), '5 Mbps');
  assert.equal(speedCap({ speedDownKbps: 10240, speedUpKbps: 2048 }), '10 down, 2 up Mbps');
  assert.equal(speedCap({ speedDownKbps: null, speedUpKbps: null }), null);
  assert.equal(speedLine({ down: 95.24, up: 40.06 }), '95.2 down, 40.1 up');
  assert.equal(speedLine({ down: null, up: 1 }), null);
});

test('uplink days turn amber with any outage and red below 99%', () => {
  assert.equal(uplinkDayTone({ date: '2026-12-01', pct: null, outages: 0 }), 'none');
  assert.equal(uplinkDayTone({ date: '2026-12-01', pct: 100, outages: 0 }), 'success');
  assert.equal(uplinkDayTone({ date: '2026-12-01', pct: 99.95, outages: 1 }), 'warning');
  assert.equal(uplinkDayTone({ date: '2026-12-01', pct: 97, outages: 3 }), 'critical');
});
