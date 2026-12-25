import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  ageItems,
  debounceItems,
  runLabel,
  runLine,
  runTone,
  startLine,
  withValue,
  type WatcherRun,
} from './watcher.ts';

const run = (changes: Partial<WatcherRun>): WatcherRun => ({
  id: 1,
  startedAt: '2026-12-25T08:00:00Z',
  finishedAt: '2026-12-25T08:00:04Z',
  reposScanned: 2,
  prsSeen: 5,
  started: 1,
  skippedDraft: 1,
  skippedAge: 0,
  skippedSeen: 3,
  skippedCap: 0,
  errors: 0,
  note: null,
  ...changes,
});

test('a run reads what it read, started and skipped', () => {
  assert.equal(runLine(run({})), 'Read 2 repositories, 5 pull requests · started 1 · skipped 3 seen, 1 draft');
  assert.equal(
    runLine(run({ reposScanned: 1, prsSeen: 1, started: 0, skippedDraft: 0, skippedSeen: 0, skippedCap: 1 })),
    'Read 1 repository, 1 pull request · started none · skipped 1 over the cap',
  );
  assert.equal(runLine(run({ finishedAt: null })), 'Looking now');
  assert.equal(
    runLine(run({ reposScanned: 0, prsSeen: 0, started: 0, skippedDraft: 0, skippedSeen: 0 })),
    'No repositories watched',
  );
  assert.equal(runLine(run({ reposScanned: 0, note: 'Held back while Claude is busy.' })), 'Held back');
});

test('a run is labelled by its worst outcome', () => {
  assert.deepEqual([runLabel(run({})), runTone(run({}))], ['1 started', 'success']);
  assert.deepEqual([runLabel(run({ started: 0 })), runTone(run({ started: 0 }))], ['Nothing new', 'neutral']);
  assert.deepEqual([runLabel(run({ errors: 2, note: 'x' })), runTone(run({ errors: 2 }))], ['2 errors', 'critical']);
  assert.deepEqual([runLabel(run({ note: 'Held' })), runTone(run({ note: 'Held' }))], ['Held', 'warning']);
  assert.equal(runLabel(run({ finishedAt: null })), 'Running');
});

test('choices read plainly and keep a saved value outside them', () => {
  assert.equal(ageItems[0]?.label, 'Opened in the last day');
  assert.equal(debounceItems[0]?.label, 'Review every push');
  assert.equal(debounceItems.find((item) => item.id === '30')?.label, 'Wait 30 minutes between reviews');
  assert.equal(debounceItems.find((item) => item.id === '240')?.label, 'Wait 4 hours between reviews');
  assert.equal(withValue(ageItems, 3, String).length, ageItems.length);
  assert.deepEqual(withValue(ageItems, 5, (days) => `${days} days`).at(-1), { id: '5', label: '5 days' });
});

test('the list says how reviews start', () => {
  assert.equal(
    startLine(true, 2),
    'New reviews wait for your approval unless you start them yourself. The watcher picks up new pull requests in 2 repositories. Change this in Settings.',
  );
  assert.equal(startLine(false, null), 'Reviews start straight away. The watcher is off. Change this in Settings.');
  assert.match(startLine(true, 0), /no repository is set to auto review/);
});
