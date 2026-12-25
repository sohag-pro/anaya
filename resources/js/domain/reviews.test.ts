import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  actions,
  agentLine,
  agentState,
  bySeverity,
  countReviews,
  filterReviews,
  findingLine,
  formatTokens,
  isPullUrl,
  resultLine,
  reviewLine,
  runLine,
  statusTone,
  totals,
  where,
  type Agent,
  type Run,
} from './reviews.ts';

const review = (
  status: Parameters<typeof statusTone>[0],
  extra: Partial<{ repo: string; number: number; title: string; author: string | null }> = {},
) => ({
  status,
  repo: 'example-org/example-app',
  number: 12,
  title: 'Add search to the orders page',
  author: 'sam',
  ...extra,
});

const run = (extra: Partial<Run>): Run => ({
  id: 1,
  specialist: 'security',
  name: 'Security',
  kind: 'specialist',
  status: 'succeeded',
  model: 'claude-opus-5-6',
  shardCount: 1,
  shardsDone: 1,
  shardsFailed: 0,
  attempts: 1,
  inputTokens: 1200,
  outputTokens: 300,
  costUsd: 0.12,
  findingCount: 2,
  error: null,
  startedAt: null,
  finishedAt: null,
  ...extra,
});

test('a review that waits for the owner is a warning, a failed one critical, a posted one a success', () => {
  assert.equal(statusTone('awaiting_approval'), 'warning');
  assert.equal(statusTone('ready'), 'warning');
  assert.equal(statusTone('failed'), 'critical');
  assert.equal(statusTone('posted'), 'success');
  assert.equal(statusTone('reviewing'), 'info');
  assert.equal(statusTone('discarded'), 'neutral');
});

test('the filters count every review once outside All', () => {
  const list = [review('ready'), review('awaiting_approval'), review('reviewing'), review('posted'), review('failed')];
  assert.deepEqual(countReviews(list), { all: 5, needs_you: 2, running: 1, done: 2 });
});

test('the search matches the repository, title and author, and #12 finds pull request 12 only', () => {
  const list = [review('ready'), review('posted', { number: 120, title: 'Fix the footer', author: 'kim' })];
  assert.equal(filterReviews(list, 'all', 'footer').length, 1);
  assert.equal(filterReviews(list, 'all', 'KIM').length, 1);
  assert.equal(filterReviews(list, 'all', 'example-app').length, 2);
  assert.deepEqual(
    filterReviews(list, 'all', '#12').map((r) => r.number),
    [12],
  );
  assert.equal(filterReviews(list, 'needs_you', '').length, 1);
});

test('findings group by severity, worst first, and skip empty groups', () => {
  const groups = bySeverity([{ severity: 'low' }, { severity: 'critical' }, { severity: 'low' }] as const);
  assert.deepEqual(
    groups.map((group) => [group.severity, group.findings.length]),
    [
      ['critical', 1],
      ['low', 2],
    ],
  );
});

test('a finding reads its file and lines, who found it and whether it blocks', () => {
  assert.equal(where({ file: 'src/a.rs', lineStart: null, lineEnd: null }), 'src/a.rs');
  assert.equal(where({ file: 'src/a.rs', lineStart: 4, lineEnd: 4 }), 'src/a.rs:4');
  assert.equal(where({ file: 'src/a.rs', lineStart: 4, lineEnd: 9 }), 'src/a.rs:4-9');
  assert.equal(
    findingLine({
      file: 'src/a.rs',
      lineStart: 4,
      lineEnd: null,
      specialists: ['Security', 'Testing'],
      nogo: true,
      included: true,
    }),
    'src/a.rs:4 · Security, Testing · Asks for a change',
  );
  assert.equal(
    findingLine({
      file: 'src/a.rs',
      lineStart: null,
      lineEnd: null,
      specialists: ['Testing'],
      nogo: false,
      included: false,
    }),
    'src/a.rs · Testing · In the minor report',
  );
});

test('a run reads its model, shards, findings, tokens and cost', () => {
  assert.equal(runLine(run({})), 'claude-opus-5-6 · 2 findings · 1.2k in, 300 out · $0.12');
  assert.equal(
    runLine(
      run({
        shardCount: 3,
        shardsDone: 1,
        shardsFailed: 1,
        status: 'running',
        inputTokens: 0,
        outputTokens: 0,
        costUsd: 0,
      }),
    ),
    'claude-opus-5-6 · 2 of 3 shards',
  );
  assert.equal(formatTokens(2_500_000), '2.5M');
});

test('totals add up every run', () => {
  assert.deepEqual(totals([run({}), run({ inputTokens: 800, outputTokens: 100, costUsd: 0.08 })]), {
    inputTokens: 2000,
    outputTokens: 400,
    costUsd: 0.2,
  });
});

test('the actions follow the status', () => {
  assert.deepEqual(actions({ status: 'awaiting_approval' }, []), {
    approve: true,
    post: false,
    flip: false,
    retry: false,
    abort: true,
    discard: true,
  });
  const ready = actions({ status: 'ready' }, [run({ status: 'failed' })]);
  assert.equal(ready.post, true);
  assert.equal(ready.retry, true);
  assert.equal(ready.abort, false);
  assert.equal(actions({ status: 'ready' }, [run({})]).retry, false);
  assert.equal(actions({ status: 'failed' }, []).retry, true);
  const posted = actions({ status: 'posted' }, []);
  assert.equal(posted.post || posted.discard || posted.abort, false);
});

test('the list says how many findings a review has, its worst and its cost', () => {
  assert.equal(resultLine({ findingCount: 3, worst: 'high', costUsd: 0.5 }), '3 findings, worst high · $0.50');
  assert.equal(resultLine({ findingCount: 0, worst: null, costUsd: 0 }), null);
});

test('only GitHub pull request links pass', () => {
  assert.equal(isPullUrl('https://github.com/example-org/example-app/pull/12'), true);
  assert.equal(isPullUrl(' https://github.com/example-org/example-app/pull/12/ '), true);
  assert.equal(isPullUrl('https://github.com/example-org/example-app/issues/12'), false);
  assert.equal(isPullUrl('example-org/example-app#12'), false);
});

test('an agent reads its state and model, noting an override', () => {
  const agent: Agent = {
    key: 'testing',
    name: 'Testing',
    description: '',
    kind: 'specialist',
    defaultModel: 'sonnet',
    modelOverride: 'haiku',
    model: 'haiku',
    wholePr: false,
    alwaysRun: false,
    enabled: true,
    runs: 4,
    failed: 1,
    findings: 6,
    costUsd: 0.4,
  };
  assert.equal(agentLine(agent), 'haiku (default sonnet) · 4 runs in 30 days · 1 failed');
  assert.deepEqual(agentState(agent), { label: 'On', tone: 'success' });
  assert.deepEqual(agentState({ enabled: true, alwaysRun: true }), { label: 'Always runs', tone: 'success' });
  assert.deepEqual(agentState({ enabled: false, alwaysRun: false }), { label: 'Off', tone: 'neutral' });
});

test('a row says when the watcher picked the review up', () => {
  const row = {
    repo: 'example-org/example-app',
    number: 12,
    author: 'octo-example',
    changedFiles: 1,
    additions: 2,
    deletions: 0,
    createdAt: '2026-12-25T08:00:00Z',
  };
  const now = new Date('2026-12-25T09:00:00Z');
  assert.ok(!reviewLine({ ...row, source: 'manual' }, now).includes('watcher'));
  assert.ok(reviewLine({ ...row, source: 'auto' }, now).endsWith(' · Picked up by the watcher'));
});
