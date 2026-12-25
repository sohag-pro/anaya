import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  canSave,
  cardState,
  groupSessions,
  isWaiting,
  modeChip,
  planItems,
  segments,
  sessionTitle,
  sourceHref,
  type AssistantMessage,
  type AssistantSession,
} from './assistant.ts';

function message(changes: Partial<AssistantMessage> = {}): AssistantMessage {
  return {
    id: 1,
    role: 'assistant',
    body: 'Hello',
    status: 'done',
    mode: 'chat',
    sources: [],
    payload: null,
    channel: 'web',
    actions: [],
    createdAt: '2027-01-05T10:00:00Z',
    ...changes,
  };
}

function session(changes: Partial<AssistantSession> = {}): AssistantSession {
  return {
    id: 1,
    title: null,
    summary: null,
    lastMessageAt: null,
    createdAt: '2027-01-05T10:00:00Z',
    archived: true,
    messageCount: 2,
    ...changes,
  };
}

test('segments split a reply at the markers it may cite', () => {
  const sources = [{ kind: 'note' as const, id: 12, title: 'Green tea' }];
  assert.deepEqual(segments('Brew at 80 degrees [[note:12]] then rest [[note:9]].', sources), [
    { text: 'Brew at 80 degrees ' },
    { source: sources[0] },
    { text: ' then rest ' },
    { text: '.' },
  ]);
  assert.deepEqual(segments('No markers', []), [{ text: 'No markers' }]);
});

test('sources open their record', () => {
  assert.equal(sourceHref({ kind: 'note', id: 3, title: 'x' }), '/notes/3');
  assert.equal(sourceHref({ kind: 'person', id: 4, title: 'x' }), '/people/4');
  assert.equal(sourceHref({ kind: 'task', id: 5, title: 'x' }), '/tasks');
  assert.equal(sourceHref({ kind: 'expense', id: 6, title: 'x' }), '/money');
});

test('the chip says where an answer came from', () => {
  assert.equal(modeChip(message({ role: 'owner' })), null);
  assert.equal(modeChip(message({ status: 'pending' }))?.label, 'Thinking');
  assert.equal(modeChip(message({ mode: 'notes' }))?.label, 'From your notes');
  assert.equal(modeChip(message({ mode: 'general' }))?.label, 'General knowledge, not from your notes');
  assert.equal(modeChip(message({ mode: 'error' }))?.tone, 'critical');
  assert.equal(modeChip(message({ mode: 'chat' })), null);
});

test('plan items and card states come from the payload', () => {
  const item = { taskId: 1, title: 'Pay rent', start: '10:30', end: '11:15', reason: '', action: 'keep' };
  assert.deepEqual(planItems(message({ mode: 'plan', payload: { state: 'proposed', items: [item] } })), [item]);
  assert.deepEqual(planItems(message({ mode: 'chat', payload: { items: [item] } })), []);
  assert.equal(cardState(message({ mode: 'plan', payload: { state: 'applied' } })), 'Applied to your tasks.');
  assert.equal(cardState(message({ mode: 'capture', payload: { state: 'cancelled' } })), 'Nothing saved.');
  assert.equal(cardState(message({ mode: 'capture', payload: { state: 'proposed' } })), null);
});

test('only finished replies can be saved, once', () => {
  assert.equal(canSave(message()), true);
  assert.equal(canSave(message({ role: 'owner' })), false);
  assert.equal(canSave(message({ status: 'pending' })), false);
  assert.equal(canSave(message({ mode: 'capture' })), false);
  assert.equal(canSave(message({ payload: { savedNoteId: 4 } })), false);
});

test('sessions group by when they were last used', () => {
  const now = new Date(2027, 0, 5, 15, 0);
  const groups = groupSessions(
    [
      session({ id: 1, archived: false }),
      session({ id: 2, lastMessageAt: new Date(2027, 0, 5, 9, 0).toISOString() }),
      session({ id: 3, lastMessageAt: new Date(2027, 0, 4, 9, 0).toISOString() }),
      session({ id: 4, lastMessageAt: new Date(2026, 11, 20).toISOString() }),
    ],
    now,
  );
  assert.deepEqual(
    groups.map((group) => [group.group, group.sessions.map((item) => item.id)]),
    [
      ['Now', [1]],
      ['Today', [2]],
      ['Yesterday', [3]],
      ['Older', [4]],
    ],
  );
  assert.equal(sessionTitle(session()), 'New conversation');
  assert.equal(sessionTitle(session({ title: 'Kitchen quote' })), 'Kitchen quote');
});

test('the page waits while a reply is pending', () => {
  assert.equal(isWaiting([message(), message({ status: 'pending' })]), true);
  assert.equal(isWaiting([message()]), false);
});
