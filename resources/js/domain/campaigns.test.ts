import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  actions,
  answerLine,
  campaignLine,
  countCampaigns,
  filterCampaigns,
  filterLog,
  isIssueUrl,
  overrun,
  pinned,
  spendLine,
  statusTone,
  taskLine,
  testsLine,
  type Card,
} from './campaigns.ts';

const row = (
  status: Parameters<typeof statusTone>[0],
  extra: Partial<{ issueNumber: number; issueTitle: string }> = {},
) => ({
  status,
  repo: 'example-org/example-app',
  issueNumber: 12,
  issueTitle: 'Add search to the orders page',
  label: 'C-1',
  ...extra,
});

const card = (extra: Partial<Card>): Card => ({
  id: 1,
  taskId: null,
  kind: 'plan_approval',
  author: 'pm',
  body: 'The plan is ready.',
  options: [
    { id: 'proceed', label: 'Proceed', destructive: false },
    { id: 'hold', label: 'Hold', destructive: false },
  ],
  recommended: 'proceed',
  status: 'open',
  answer: null,
  pinned: true,
  createdAt: '2026-12-20T10:00:00Z',
  answeredAt: null,
  ...extra,
});

test('status tones', () => {
  assert.equal(statusTone('running'), 'info');
  assert.equal(statusTone('awaiting_plan_approval'), 'warning');
  assert.equal(statusTone('completed'), 'success');
  assert.equal(statusTone('failed'), 'critical');
  assert.equal(statusTone('no_changes'), 'neutral');
});

test('proposals stay out of the list filters', () => {
  const rows = [row('awaiting_approval'), row('running'), row('completed'), row('failed')];
  assert.deepEqual(countCampaigns(rows), { all: 3, active: 1, finished: 2 });
});

test('search by issue number or words', () => {
  const rows = [row('running'), row('running', { issueNumber: 30, issueTitle: 'Fix the login page' })];
  assert.equal(filterCampaigns(rows, 'all', '#30').length, 1);
  assert.equal(filterCampaigns(rows, 'all', 'login').length, 1);
  assert.equal(filterCampaigns(rows, 'all', 'example-org').length, 2);
  assert.equal(filterCampaigns(rows, 'finished', '').length, 0);
});

test('what the owner may do', () => {
  assert.equal(actions({ status: 'awaiting_approval', reengagedAsId: null, umbrellaPrUrl: null }).engage, true);
  assert.equal(actions({ status: 'running', reengagedAsId: null, umbrellaPrUrl: null }).hold, true);
  assert.equal(actions({ status: 'paused', reengagedAsId: null, umbrellaPrUrl: null }).resume, true);
  assert.equal(actions({ status: 'failed', reengagedAsId: null, umbrellaPrUrl: null }).reengage, true);
  assert.equal(actions({ status: 'failed', reengagedAsId: 9, umbrellaPrUrl: null }).reengage, false);
  assert.equal(actions({ status: 'completed', reengagedAsId: null, umbrellaPrUrl: 'x' }).chat, false);
});

test('spend against the forecast', () => {
  assert.equal(
    spendLine({ spendUsd: 3, forecastUsd: 10, callsUsed: 4, callsCap: 50 }),
    '$3.00 of about $10.00 · 4 of 50 calls',
  );
  assert.equal(overrun({ spendUsd: 15, forecastUsd: 10 }), true);
  assert.equal(overrun({ spendUsd: 14, forecastUsd: 10 }), false);
  assert.equal(overrun({ spendUsd: 14, forecastUsd: null }), false);
});

test('a campaign line', () => {
  const line = campaignLine(
    {
      repo: 'example-org/example-app',
      issueNumber: 12,
      createdAt: '2026-12-20T10:00:00Z',
      source: 'issue_watch',
      tasks: 3,
      tasksDone: 1,
    },
    new Date('2026-12-20T12:00:00Z'),
  );
  assert.ok(line.startsWith('example-org/example-app#12 · 1 of 3 tasks done · '));
  assert.ok(line.endsWith('Picked up by the issue watch'));
});

test('issue links', () => {
  assert.equal(isIssueUrl('https://github.com/example-org/example-app/issues/12'), true);
  assert.equal(isIssueUrl('https://github.com/example-org/example-app/pull/12'), false);
});

test('cards: pinned and answered', () => {
  assert.equal(pinned([card({ pinned: false }), card({ id: 2 })])?.id, 2);
  assert.equal(pinned([card({ status: 'answered' })]), null);
  assert.equal(answerLine(card({ status: 'answered', answer: 'Hold' })), 'You answered: Hold');
  assert.equal(answerLine(card({ status: 'withdrawn' })), 'No longer needed.');
  assert.equal(answerLine(card({})), null);
});

test('task and test lines', () => {
  assert.equal(
    taskLine({ kind: 'build', attempts: 2, costUsd: 0, dependsOn: [1, 2] }),
    'Build · 2 attempts · After T1, T2',
  );
  assert.equal(
    testsLine({ files: [], tests: { mode: 'related', failed: ['a'], known: [] }, summary: '' }),
    'The related tests ran · 1 failed',
  );
});

test('log filter', () => {
  const events = [{ group: 'plan' as const }, { group: 'build' as const }];
  assert.equal(filterLog(events, 'all').length, 2);
  assert.equal(filterLog(events, 'build').length, 1);
});
