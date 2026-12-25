import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  detailLine,
  kindLabel,
  messageTitle,
  minutesUntil,
  noteHref,
  preview,
  statusChip,
  windowLine,
  type WhatsAppMessage,
} from './whatsapp.ts';

function message(changes: Partial<WhatsAppMessage> = {}): WhatsAppMessage {
  return {
    id: 1,
    direction: 'out',
    kind: 'text',
    body: 'Hello',
    status: 'sent',
    error: null,
    sentAt: '2026-12-25T10:00:00Z',
    statusAt: null,
    createdAt: '2026-12-25T10:00:00Z',
    alert: null,
    template: false,
    card: null,
    buttons: [],
    replyId: null,
    media: null,
    ...changes,
  };
}

const media = {
  mime: 'image/jpeg',
  filename: null,
  voice: false,
  sizeBytes: 10,
  noteId: null,
  packetId: null,
  saved: false,
  skipped: null,
};

test('each status has a label and a tone', () => {
  assert.deepEqual(statusChip('read'), { label: 'Read', tone: 'success' });
  assert.deepEqual(statusChip('failed'), { label: 'Failed', tone: 'critical' });
  assert.equal(statusChip('skipped_window').tone, 'warning');
  assert.equal(statusChip('held').label, 'Waiting');
});

test('the title says who wrote it and what it is', () => {
  assert.equal(messageTitle(message()), 'Anaya · Message');
  assert.equal(messageTitle(message({ direction: 'in', kind: 'voice' })), 'You · Voice note');
  assert.equal(kindLabel('reaction'), 'Other');
});

test('the preview falls back to the media when there is no caption', () => {
  assert.equal(preview(message({ body: 'One\n two' })), 'One two');
  assert.equal(preview(message({ body: 'abcdefghij' }), 6), 'abcde…');
  assert.equal(preview(message({ body: '', kind: 'image', media })), 'Photo');
  assert.equal(preview(message({ body: '', kind: 'document', media: { ...media, filename: 'lease.pdf' } })), 'lease.pdf');
  assert.equal(preview(message({ body: '' })), '');
});

test('the detail line explains the window and where media went', () => {
  assert.equal(detailLine(message()), null);
  assert.equal(detailLine(message({ error: 'Token expired (code 190)' })), 'Token expired (code 190)');
  assert.match(detailLine(message({ status: 'skipped_window' })) ?? '', /not urgent/);
  assert.match(detailLine(message({ status: 'held' })) ?? '', /next message/);
  assert.match(detailLine(message({ template: true })) ?? '', /template/);
  assert.equal(detailLine(message({ media: { ...media, noteId: 4 } })), 'Saved to Notes');
  assert.equal(detailLine(message({ media: { ...media, skipped: 'Too big' } })), 'Not saved: Too big');
  assert.equal(detailLine(message({ buttons: ['Done', 'Snooze 1 hour'] })), 'Buttons: Done, Snooze 1 hour');
});

test('saved media links into Notes', () => {
  assert.equal(noteHref(media), null);
  assert.equal(noteHref({ ...media, noteId: 4 }), '/notes/4');
  assert.equal(noteHref({ ...media, noteId: 4, packetId: 2 }), '/notes/packets/2');
});

test('the window line shows the time left', () => {
  const now = new Date('2026-12-25T10:00:00Z');
  assert.equal(minutesUntil('2026-12-25T12:30:30Z', now), 150);
  assert.equal(minutesUntil('2026-12-25T09:00:00Z', now), 0);
  assert.deepEqual(
    windowLine({ open: true, until: '2026-12-25T12:30:00Z', lastInbound: null, lastOutbound: null }, now),
    { label: 'Open for 2 h 30 min', tone: 'success' },
  );
  assert.deepEqual(
    windowLine({ open: true, until: '2026-12-25T10:45:00Z', lastInbound: null, lastOutbound: null }, now),
    { label: 'Open for 45 min', tone: 'warning' },
  );
  assert.equal(
    windowLine({ open: false, until: null, lastInbound: null, lastOutbound: null }, now).label,
    'Closed: you have not written yet',
  );
  assert.match(
    windowLine({ open: false, until: '2026-12-24T10:00:00Z', lastInbound: '2026-12-23T10:00:00Z', lastOutbound: null }, now)
      .label,
    /send any message/,
  );
});
