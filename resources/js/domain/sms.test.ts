import { test } from 'node:test';
import assert from 'node:assert/strict';
import { classChip, deviceLine, expenseHref, outcomeLine, preview, type SmsMessage } from './sms.ts';

function message(changes: Partial<SmsMessage> = {}): SmsMessage {
  return {
    id: 1,
    sender: 'EXAMPLE',
    body: 'Hello',
    sim: null,
    sentAt: null,
    receivedAt: '2026-12-25T10:00:00Z',
    classification: 'ignored',
    outcome: { expenseIds: [], recognizedUnparsed: false, webPushSent: null, otpDelivery: null, noteId: null },
    battery: null,
    power: null,
    network: null,
    ...changes,
  };
}

test('each class has a label and a tone', () => {
  assert.deepEqual(classChip('otp'), { label: 'Code', tone: 'warning' });
  assert.deepEqual(classChip('expense'), { label: 'Expense', tone: 'success' });
  assert.equal(classChip('ignored').tone, 'neutral');
});

test('the preview is one line and cut short', () => {
  assert.equal(preview('One\n  two\tthree'), 'One two three');
  assert.equal(preview('abcdefghij', 6), 'abcde…');
  assert.equal(preview('abc', 6), 'abc');
});

test('the outcome says what routing did', () => {
  const base = message().outcome;
  assert.equal(outcomeLine(message()), null);
  assert.equal(outcomeLine(message({ outcome: { ...base, expenseIds: [4] } })), 'Added 1 expense');
  assert.equal(outcomeLine(message({ outcome: { ...base, expenseIds: [4, 5] } })), 'Added 2 expenses');
  assert.match(outcomeLine(message({ outcome: { ...base, recognizedUnparsed: true } })) ?? '', /no template/);
  assert.equal(outcomeLine(message({ outcome: { ...base, otpDelivery: 'push' } })), 'Code sent to your browsers');
  assert.equal(outcomeLine(message({ outcome: { ...base, otpDelivery: 'disabled' } })), 'Code alerts are off');
  assert.equal(outcomeLine(message({ outcome: { ...base, otpDelivery: 'timeout' } })), 'Code not delivered: timeout');
  assert.equal(expenseHref(7), '/money?focus=7');
});

test('the device line joins what the phone reported', () => {
  assert.equal(deviceLine(message()), null);
  assert.equal(
    deviceLine(message({ sim: 'SIM1', battery: 64, power: 'true', network: 'Wi-Fi' })),
    'SIM1 · 64%, charging · Wi-Fi',
  );
  assert.equal(deviceLine(message({ battery: 12, power: 'false' })), '12%');
});
