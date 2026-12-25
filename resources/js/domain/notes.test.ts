import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatBytes, inFlight, itemCount, noteSource, statusChip } from './notes.ts';

test('sizes read in the largest whole unit', () => {
  assert.equal(formatBytes(1), '1 byte');
  assert.equal(formatBytes(812), '812 bytes');
  assert.equal(formatBytes(4_400_000), '4.2 MB');
  assert.equal(formatBytes(50 * 1024 * 1024), '50 MB');
});

test('a source line names the kind and where it came from', () => {
  assert.equal(noteSource({ kind: 'link', host: 'example.com', fileName: null, sizeBytes: 0 }), 'Link · example.com');
  assert.equal(
    noteSource({ kind: 'doc', host: null, fileName: 'report.pdf', sizeBytes: 2048 }),
    'Document · report.pdf · 2.0 KB',
  );
  assert.equal(noteSource({ kind: 'text', host: null, fileName: 'paste.txt', sizeBytes: 40 }), 'Text');
});

test('only unfinished work gets a chip', () => {
  assert.equal(statusChip('ready'), null);
  assert.deepEqual(statusChip('failed'), { label: 'Failed', tone: 'critical' });
  assert.equal(statusChip('embedding')?.label, 'Indexing');
  assert.ok(inFlight('queued'));
  assert.ok(!inFlight('failed'));
  assert.equal(itemCount(1), '1 item');
});
