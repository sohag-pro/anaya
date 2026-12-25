import { test } from 'node:test';
import assert from 'node:assert/strict';
import { accountState, hoursText, parseHours, senderLine, sourceLine, subjectOf } from './mail.ts';

test('the sender reads as a name, with the person in People when it differs', () => {
  assert.equal(senderLine({ fromName: 'Rafi', fromEmail: 'rafi@example.com', person: null }), 'Rafi');
  assert.equal(
    senderLine({ fromName: null, fromEmail: 'rafi@example.com', person: { id: 1, name: 'Rafi Ahmed', vip: true } }),
    'rafi@example.com (Rafi Ahmed)',
  );
  assert.equal(senderLine({ fromName: null, fromEmail: null, person: null }), 'Unknown sender');
  assert.equal(subjectOf({ subject: '  ' }), '(no subject)');
});

test('the verdict says who decided it', () => {
  assert.equal(sourceLine({ source: 'model', confidence: 0.914, rule: null }), 'Model, 91% sure');
  assert.equal(sourceLine({ source: 'rule', confidence: null, rule: 'Muted sender' }), 'Rule: Muted sender');
  assert.equal(sourceLine({ source: 'fallback', confidence: null, rule: null }), 'Keywords');
  assert.equal(sourceLine({ source: null, confidence: null, rule: null }), null);
});

test('an account shows its error first, then whether it is online', () => {
  assert.deepEqual(accountState({ enabled: false, lastError: 'x', lastCheckedAt: null }), {
    label: 'Paused',
    tone: 'neutral',
  });
  assert.deepEqual(accountState({ enabled: true, lastError: 'Sign-in refused', lastCheckedAt: null }), {
    label: 'Sign-in refused',
    tone: 'critical',
  });
  assert.equal(accountState({ enabled: true, lastError: null, lastCheckedAt: '2026-12-25T10:00:00Z' }).label, 'Online');
});

test('digest hours round-trip through the setting', () => {
  assert.deepEqual(parseHours('8, 11, 14, 17, 20'), [8, 11, 14, 17, 20]);
  assert.deepEqual(parseHours('20 8 8 25'), [8, 20]);
  assert.equal(hoursText([20, 8, 8, 30]), '8, 20');
});
