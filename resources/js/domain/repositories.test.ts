import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  autoComments,
  autoTrust,
  bucketLine,
  bucketTone,
  countRepos,
  factsLine,
  filterRepos,
  githubProblem,
  lessonSource,
  listOf,
  repoGroup,
  repoState,
  scopeRows,
  syncLine,
} from './repositories.ts';

const ready = {
  fullName: 'example-org/example-app',
  description: 'The main app',
  archived: false,
  disabled: false,
  canPush: true,
  enabled: true,
  localPath: '/home/sam/Code/example-app',
};

test('a repository shows why it cannot be used before whether it has a checkout', () => {
  assert.deepEqual(repoState(ready), { label: 'Ready', tone: 'success' });
  assert.deepEqual(repoState({ ...ready, localPath: null }), { label: 'No checkout', tone: 'info' });
  assert.deepEqual(repoState({ ...ready, enabled: false }), { label: 'Off', tone: 'neutral' });
  assert.deepEqual(repoState({ ...ready, canPush: false }), { label: 'Read only', tone: 'warning' });
  assert.deepEqual(repoState({ ...ready, disabled: true }), { label: 'Disabled on GitHub', tone: 'critical' });
  assert.deepEqual(repoState({ ...ready, archived: true, disabled: true }), { label: 'Archived', tone: 'neutral' });
});

test('filters group repositories and search their names and descriptions', () => {
  const docs = { ...ready, fullName: 'example-org/docs', description: null, localPath: null };
  const old = { ...ready, fullName: 'example-org/old', description: null, archived: true };
  const repos = [ready, docs, old];
  assert.equal(repoGroup(docs), 'attention');
  assert.equal(repoGroup(old), 'off');
  assert.deepEqual(countRepos(repos), { all: 3, ready: 1, attention: 1, off: 1 });
  assert.deepEqual(
    filterRepos(repos, 'all', 'MAIN').map((repo) => repo.fullName),
    ['example-org/example-app'],
  );
  assert.deepEqual(
    filterRepos(repos, 'attention').map((repo) => repo.fullName),
    ['example-org/docs'],
  );
});

test('the facts line names visibility, branch, last push and a hand-added source', () => {
  const now = new Date('2026-12-25T12:00:00Z');
  assert.equal(
    factsLine({ visibility: 'private', defaultBranch: 'main', pushedAt: '2026-12-25T10:00:00Z', source: 'manual' }, now),
    'Private · main · Pushed 2 hours ago · Added by hand',
  );
  assert.equal(factsLine({ visibility: null, defaultBranch: 'develop', pushedAt: null, source: 'github' }, now), 'develop');
});

test('the sync line says when, what changed, or why it failed', () => {
  const now = new Date('2026-12-25T12:00:00Z');
  assert.equal(syncLine(null, now), 'Not synced with GitHub yet.');
  assert.equal(
    syncLine({ at: '2026-12-25T11:59:30Z', added: 1, updated: 4, error: null }, now),
    'Synced now: 1 new, 4 refreshed.',
  );
  assert.equal(
    syncLine({ at: '2026-12-25T11:59:30Z', added: 0, updated: 0, error: 'gh is not signed in.' }, now),
    'The last sync (now) failed: gh is not signed in.',
  );
});

test('gh problems surface the error first, then missing scopes', () => {
  assert.equal(githubProblem({ checked: false, login: null, error: null, missingScopes: [] }), null);
  assert.equal(githubProblem({ checked: true, login: 'octo-example', error: null, missingScopes: [] }), null);
  assert.equal(githubProblem({ checked: true, login: null, error: 'gh is missing.', missingScopes: [] }), 'gh is missing.');
  assert.equal(
    githubProblem({ checked: true, login: 'octo-example', error: null, missingScopes: ['workflow', 'security_events'] }),
    'The GitHub token is missing workflow and security_events.',
  );
});

test('rate-limit buckets read as what is left, with a warning under a fifth', () => {
  assert.equal(bucketLine({ limit: 5000, remaining: 4990 }), '4,990 of 5,000 left');
  assert.equal(bucketTone({ limit: 5000, remaining: 4990 }), 'success');
  assert.equal(bucketTone({ limit: 5000, remaining: 999 }), 'warning');
  assert.equal(bucketTone({ limit: 5000, remaining: 0 }), 'critical');
});

test('scope rows say granted, missing, or unknown for tokens that list none', () => {
  const required = ['repo', 'workflow', 'security_events'];
  assert.deepEqual(
    scopeRows(required, { scopes: ['repo'], missing_scopes: ['workflow', 'security_events'] }).map((row) => row.state),
    ['granted', 'missing', 'missing'],
  );
  assert.deepEqual(
    scopeRows(required, { scopes: null, missing_scopes: [] }).map((row) => row.state),
    ['unknown', 'unknown', 'unknown'],
  );
});

test('lists read as plain sentences', () => {
  assert.equal(listOf([]), '');
  assert.equal(listOf(['repo']), 'repo');
  assert.equal(listOf(['repo', 'workflow', 'security_events']), 'repo, workflow and security_events');
});

test('automatic behaviour follows the visibility and fails closed', () => {
  assert.equal(autoComments({ visibility: 'private' }), 'milestones');
  assert.equal(autoComments({ visibility: null }), 'minimal');
  assert.equal(autoTrust({ visibility: 'internal' }), 'auto');
  assert.equal(autoTrust({ visibility: 'public' }), 'approval');
  assert.equal(autoTrust({ visibility: null }), 'approval');
});

test('lessons from missions say so', () => {
  assert.equal(lessonSource('campaign'), 'From a mission');
  assert.equal(lessonSource('review'), 'review');
});
