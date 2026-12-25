import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  isLive,
  offsiteTone,
  runLabel,
  runLine,
  runTone,
  stepLabel,
  tiersLine,
  whereLine,
  type Archive,
  type Run,
} from './backups.ts';

const now = new Date('2026-12-25T12:00:00Z');

const run = (patch: Partial<Run> = {}): Run => ({
  id: 1,
  kind: 'backup',
  trigger: 'schedule',
  status: 'ok',
  stale: null,
  step: 'retention',
  archive: '2026-12-25-11-00-00.zip',
  sizeBytes: 1000,
  local: true,
  drive: true,
  log: [],
  error: null,
  startedAt: '2026-12-25T11:00:00Z',
  finishedAt: '2026-12-25T11:02:00Z',
  createdAt: '2026-12-25T11:00:00Z',
  ...patch,
});

test('runs read in plain words', () => {
  assert.equal(runLabel(run()), 'Done');
  assert.equal(runLabel(run({ status: 'partial' })), 'Local only');
  assert.equal(runLabel(run({ kind: 'restore' })), 'Restored');
  assert.equal(runLabel(run({ status: 'running', stale: 'abandoned' })), 'Stopped responding');
  assert.equal(runTone(run({ status: 'failed' })), 'critical');
  assert.equal(runLine(run(), now), 'Backup on schedule · 2 min');
  assert.equal(isLive(run({ status: 'queued' })), true);
  assert.equal(isLive(run({ status: 'running', stale: 'abandoned' })), false);
});

test('steps and tiers read in plain words', () => {
  assert.equal(stepLabel('dump'), 'Dumping the database');
  assert.equal(stepLabel('drive retry 2'), 'Retrying Google Drive (attempt 2)');
  const archive: Archive = {
    name: 'a.zip',
    at: '',
    size: 1,
    local: true,
    drive: false,
    preRestore: false,
    tiers: ['hourly', 'daily'],
  };
  assert.equal(tiersLine(archive), 'Hourly · Daily');
  assert.equal(tiersLine({ ...archive, tiers: [] }), 'Goes at the next sweep');
  assert.equal(tiersLine({ ...archive, preRestore: true }), 'Snapshot before a restore');
  assert.equal(whereLine(archive), 'On this server only');
});

test('an offsite copy older than three hours is a warning', () => {
  assert.equal(offsiteTone('2026-12-25T10:00:00Z', now), 'success');
  assert.equal(offsiteTone('2026-12-25T08:00:00Z', now), 'warning');
  assert.equal(offsiteTone(null, now), 'warning');
});

test('the run log splits into steps and notes', async () => {
  const { parseLog } = await import('./backups.ts');
  assert.deepEqual(parseLog(['10:00:00 dump', '10:00:04   sealed a.zip, 10 bytes', 'garbage']), [
    { time: '10:00:00', kind: 'step', text: 'Dumping the database' },
    { time: '10:00:04', kind: 'note', text: 'sealed a.zip, 10 bytes' },
  ]);
});
