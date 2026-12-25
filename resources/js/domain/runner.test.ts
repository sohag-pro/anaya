import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  actionsFor,
  armLabel,
  containerLabel,
  containerTone,
  durationText,
  groupContainers,
  hostState,
  purposeLabel,
  reapLine,
  recipeLine,
  type ContainerRow,
  type Environment,
  type ReapSummary,
  type Setup,
  type Snapshot,
} from './runner.ts';

const row: ContainerRow = {
  id: 'a1',
  name: 'anaya-r1-example-app_app_1',
  image: 'localhost/anaya-env:0123456789abcdef',
  status: 'running',
  health: null,
  project: 'anaya-r1-example-app',
  service: 'app',
  cpu: 1.5,
  mem: 1000,
  environment_id: 1,
  orphan: null,
};

test('only settled environments offer actions', () => {
  assert.deepEqual(actionsFor('provisioning'), []);
  assert.deepEqual(actionsFor('repairing'), []);
  assert.deepEqual(actionsFor('ready'), ['arm', 'restart', 'stop', 'destroy']);
  assert.deepEqual(actionsFor('stopped'), ['arm', 'destroy']);
  assert.deepEqual(actionsFor('none'), ['arm']);
  assert.deepEqual(actionsFor('destroyed'), ['arm']);
  assert.equal(armLabel('none'), 'Build');
  assert.equal(armLabel('failed'), 'Rebuild');
});

test('containers read their health from the status', () => {
  assert.equal(containerTone(row), 'success');
  assert.equal(containerLabel(row), 'Running');
  assert.equal(containerTone({ ...row, health: 'unhealthy' }), 'critical');
  assert.equal(containerLabel({ ...row, status: 'exited' }), 'Exited');
  assert.equal(containerTone({ ...row, orphan: 'idle_ttl' }), 'warning');
});

test('containers group by project with strays last', () => {
  const groups = groupContainers([{ ...row, project: null, name: 'postgres' }, row, { ...row, project: 'anaya-r0-a' }]);
  assert.deepEqual(
    groups.map((group) => group.project),
    ['anaya-r0-a', 'anaya-r1-example-app', 'Other'],
  );
});

test('the host state follows setup, then the snapshot', () => {
  const setup: Setup = {
    enabled: true,
    configured: true,
    missing: [],
    host: 'runner.example.test',
    user: 'runner',
    maxRunning: 2,
    idleStopMinutes: 30,
  };
  assert.equal(hostState({ ...setup, enabled: false }, null).label, 'Off');
  assert.equal(hostState({ ...setup, configured: false }, null).label, 'Not set up');
  assert.equal(hostState(setup, null).label, 'Checking');
  const snapshot = { health: { reachable: false } } as Snapshot;
  assert.equal(hostState(setup, snapshot).tone, 'critical');
});

test('recipes and runs read as one line', () => {
  const env = {
    source: 'generated',
    toolchain: { php: '8.3', node: '22' },
    services: ['mysql', 'redis'],
  } as Environment;
  assert.equal(recipeLine(env), 'Generated recipe · PHP 8.3 · Node 22 · With mysql, redis');
  assert.equal(durationText(null), null);
  assert.equal(durationText(450), '450 ms');
  assert.equal(durationText(42_000), '42 s');
  assert.equal(durationText(125_000), '2 min 5 s');
});

test('the reap summary says what changed', () => {
  const summary: ReapSummary = {
    at: null,
    reachable: true,
    torn_down: [],
    idle_stopped: ['anaya-r1-a'],
    orphans: [],
    images_removed: ['x', 'y'],
    housekeeping_deferred: false,
    disk_pct: 40,
    errors: [],
  };
  assert.equal(reapLine(summary), '1 stopped while idle, 2 images removed.');
  assert.equal(reapLine({ ...summary, idle_stopped: [], images_removed: [] }), 'Nothing to clean up.');
  assert.equal(reapLine({ ...summary, reachable: false }), 'The runner was offline, so nothing else ran.');
});

test('a mission run reads as the mission', () => {
  assert.equal(purposeLabel('campaign:12'), 'Mission C-12');
  assert.equal(purposeLabel('manual'), 'manual');
});
