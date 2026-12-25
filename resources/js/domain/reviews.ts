// Reviews: how a review's status, its findings and its specialist runs read, and what the owner
// may do with it.

import type { Tone } from '@anaya/ui';
import { formatRelative } from '../lib/format.ts';
import { formatUsd } from './claude.ts';

export type ReviewStatus =
  | 'queued'
  | 'fetching'
  | 'awaiting_approval'
  | 'waiting'
  | 'triaging'
  | 'reviewing'
  | 'summarizing'
  | 'ready'
  | 'posting'
  | 'posted'
  | 'failed'
  | 'aborted'
  | 'discarded';

export type Severity = 'critical' | 'high' | 'medium' | 'low' | 'info';
export type RunStatus = 'queued' | 'running' | 'held' | 'succeeded' | 'partial' | 'failed' | 'skipped' | 'aborted';
export type AgentKind = 'triage' | 'specialist' | 'summary';
export type ReviewFilter = 'all' | 'needs_you' | 'running' | 'done';

export interface Review {
  id: number;
  repo: string;
  number: number;
  url: string;
  title: string;
  author: string | null;
  baseRef: string;
  headRef: string;
  headSha: string | null;
  additions: number;
  deletions: number;
  changedFiles: number;
  status: ReviewStatus;
  source: 'manual' | 'auto';
  summary: string | null;
  error: string | null;
  postedUrl: string | null;
  postedAt: string | null;
  approvedAt: string | null;
  heldUntil: string | null;
  createdAt: string;
  updatedAt: string;
}

/** A row of the list, with its totals. */
export interface ReviewRow extends Review {
  findingCount: number;
  worst: Severity | null;
  costUsd: number;
}

export interface Finding {
  id: number;
  severity: Severity;
  file: string;
  lineStart: number | null;
  lineEnd: number | null;
  title: string;
  message: string;
  confidence: 'high' | 'medium' | 'low';
  specialists: string[];
  included: boolean;
  nogo: boolean;
}

export interface Run {
  id: number;
  specialist: string;
  name: string;
  kind: AgentKind;
  status: RunStatus;
  model: string | null;
  shardCount: number;
  shardsDone: number;
  shardsFailed: number;
  attempts: number;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  findingCount: number;
  error: string | null;
  startedAt: string | null;
  finishedAt: string | null;
}

export interface PullChoice {
  number: number;
  title: string;
  author: string | null;
  url: string;
  draft: boolean;
  updatedAt: string;
}

export interface Pulls {
  repo: number | null;
  items: PullChoice[];
  error: string | null;
}

export const statusLabel: Record<ReviewStatus, string> = {
  queued: 'Queued',
  fetching: 'Reading the pull request',
  awaiting_approval: 'Waiting for approval',
  waiting: 'Waiting for Claude',
  triaging: 'Picking specialists',
  reviewing: 'Reviewing',
  summarizing: 'Writing the summary',
  ready: 'Ready to post',
  posting: 'Posting',
  posted: 'Posted',
  failed: 'Failed',
  aborted: 'Stopped',
  discarded: 'Discarded',
};

const running: ReviewStatus[] = ['queued', 'fetching', 'waiting', 'triaging', 'reviewing', 'summarizing', 'posting'];
const needsYou: ReviewStatus[] = ['awaiting_approval', 'ready'];

export function isRunning(status: ReviewStatus): boolean {
  return running.includes(status);
}

export function statusTone(status: ReviewStatus): Tone {
  if (needsYou.includes(status)) return 'warning';
  if (status === 'failed') return 'critical';
  if (status === 'posted') return 'success';
  if (isRunning(status)) return 'info';
  return 'neutral';
}

export const filterLabel: Record<ReviewFilter, string> = {
  all: 'All',
  needs_you: 'Needs you',
  running: 'Running',
  done: 'Done',
};

export function inFilter(status: ReviewStatus, filter: ReviewFilter): boolean {
  switch (filter) {
    case 'needs_you':
      return needsYou.includes(status);
    case 'running':
      return isRunning(status);
    case 'done':
      return !needsYou.includes(status) && !isRunning(status);
    default:
      return true;
  }
}

export function countReviews(reviews: Pick<Review, 'status'>[]): Record<ReviewFilter, number> {
  const count = (filter: ReviewFilter) => reviews.filter((review) => inFilter(review.status, filter)).length;
  return { all: reviews.length, needs_you: count('needs_you'), running: count('running'), done: count('done') };
}

/** Reviews in the filter whose repository, number, title or author match the search. `#12` finds pull request 12. */
export function filterReviews<T extends Pick<Review, 'status' | 'repo' | 'number' | 'title' | 'author'>>(
  reviews: T[],
  filter: ReviewFilter,
  search: string,
): T[] {
  const query = search.trim().toLowerCase();
  const number = /^#(\d+)$/.exec(query);
  return reviews.filter((review) => {
    if (!inFilter(review.status, filter)) return false;
    if (!query) return true;
    if (number) return review.number === Number(number[1]);
    return [review.repo, review.title, review.author ?? '', `#${review.number}`].some((text) =>
      text.toLowerCase().includes(query),
    );
  });
}

export const severities: Severity[] = ['critical', 'high', 'medium', 'low', 'info'];

export const severityLabel: Record<Severity, string> = {
  critical: 'Critical',
  high: 'High',
  medium: 'Medium',
  low: 'Low',
  info: 'Info',
};

export const severityTone: Record<Severity, Tone> = {
  critical: 'critical',
  high: 'critical',
  medium: 'warning',
  low: 'info',
  info: 'neutral',
};

/** Findings by severity, worst first, leaving out severities with none. */
export function bySeverity<T extends Pick<Finding, 'severity'>>(
  findings: T[],
): { severity: Severity; findings: T[] }[] {
  return severities
    .map((severity) => ({ severity, findings: findings.filter((finding) => finding.severity === severity) }))
    .filter((group) => group.findings.length > 0);
}

/** "src/app.rs:12", "src/app.rs:12-18" or the file alone. */
export function where(finding: Pick<Finding, 'file' | 'lineStart' | 'lineEnd'>): string {
  if (!finding.lineStart) return finding.file;
  if (finding.lineEnd && finding.lineEnd !== finding.lineStart) {
    return `${finding.file}:${finding.lineStart}-${finding.lineEnd}`;
  }
  return `${finding.file}:${finding.lineStart}`;
}

/** The finding's line under its title: where, who found it, and whether it asks for a change. */
export function findingLine(
  finding: Pick<Finding, 'file' | 'lineStart' | 'lineEnd' | 'specialists' | 'nogo' | 'included'>,
): string {
  const parts = [where(finding), finding.specialists.join(', ')];
  if (finding.nogo) parts.push('Asks for a change');
  else if (!finding.included) parts.push('In the minor report');
  return parts.filter(Boolean).join(' · ');
}

export const runLabel: Record<RunStatus, string> = {
  queued: 'Queued',
  running: 'Running',
  held: 'Waiting for Claude',
  succeeded: 'Done',
  partial: 'Partly done',
  failed: 'Failed',
  skipped: 'Skipped',
  aborted: 'Stopped',
};

export const runTone: Record<RunStatus, Tone> = {
  queued: 'neutral',
  running: 'info',
  held: 'warning',
  succeeded: 'success',
  partial: 'warning',
  failed: 'critical',
  skipped: 'neutral',
  aborted: 'neutral',
};

/** "1.2k", "980": token counts read short. */
export function formatTokens(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}k`;
  return String(count);
}

/** A run's line: model, shards, findings, tokens and cost. */
export function runLine(run: Run): string {
  const parts: string[] = [];
  if (run.model) parts.push(run.model);
  if (run.shardCount > 1) parts.push(`${run.shardsDone + run.shardsFailed} of ${run.shardCount} shards`);
  if (run.kind === 'specialist' && (run.status === 'succeeded' || run.status === 'partial')) {
    parts.push(run.findingCount === 1 ? '1 finding' : `${run.findingCount} findings`);
  }
  if (run.inputTokens || run.outputTokens) {
    parts.push(`${formatTokens(run.inputTokens)} in, ${formatTokens(run.outputTokens)} out`);
  }
  if (run.costUsd > 0) parts.push(formatUsd(run.costUsd));
  return parts.join(' · ');
}

export function totals(runs: Pick<Run, 'inputTokens' | 'outputTokens' | 'costUsd'>[]): {
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
} {
  return runs.reduce(
    (sum, run) => ({
      inputTokens: sum.inputTokens + run.inputTokens,
      outputTokens: sum.outputTokens + run.outputTokens,
      costUsd: sum.costUsd + run.costUsd,
    }),
    { inputTokens: 0, outputTokens: 0, costUsd: 0 },
  );
}

/** What the owner may do with a review in its status. */
export function actions(review: Pick<Review, 'status'>, runs: Pick<Run, 'status' | 'kind'>[]) {
  const failedRuns = runs.some(
    (run) =>
      run.kind === 'specialist' && (run.status === 'failed' || run.status === 'partial' || run.status === 'aborted'),
  );
  const finished = review.status === 'failed' || review.status === 'aborted' || review.status === 'ready';
  return {
    approve: review.status === 'awaiting_approval',
    post: review.status === 'ready',
    flip: review.status === 'ready',
    retry: review.status === 'failed' || (finished && failedRuns),
    abort: ['queued', 'fetching', 'awaiting_approval', 'waiting', 'triaging', 'reviewing'].includes(review.status),
    discard: ['awaiting_approval', 'ready', 'failed', 'aborted'].includes(review.status),
  };
}

/** The row's line: pull request, author, size, when, and whether the watcher picked it up. */
export function reviewLine(
  review: Pick<Review, 'repo' | 'number' | 'author' | 'changedFiles' | 'additions' | 'deletions' | 'createdAt'> &
    Partial<Pick<Review, 'source'>>,
  now?: Date,
): string {
  const parts = [`${review.repo}#${review.number}`];
  if (review.author) parts.push(review.author);
  if (review.changedFiles) {
    parts.push(
      `${review.changedFiles === 1 ? '1 file' : `${review.changedFiles} files`}, +${review.additions} -${review.deletions}`,
    );
  }
  parts.push(formatRelative(review.createdAt, now));
  if (review.source === 'auto') parts.push('Picked up by the watcher');
  return parts.join(' · ');
}

/** What the list says about a review's findings and cost. */
export function resultLine(row: Pick<ReviewRow, 'findingCount' | 'worst' | 'costUsd'>): string | null {
  const parts: string[] = [];
  if (row.findingCount) {
    const count = row.findingCount === 1 ? '1 finding' : `${row.findingCount} findings`;
    parts.push(row.worst ? `${count}, worst ${severityLabel[row.worst].toLowerCase()}` : count);
  }
  if (row.costUsd > 0) parts.push(formatUsd(row.costUsd));
  return parts.length ? parts.join(' · ') : null;
}

/** Whether a link is a GitHub pull request link the server will take. */
export function isPullUrl(url: string): boolean {
  return /^https?:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/pull\/\d+\/?$/.test(url.trim());
}

// Prompts.

export interface Agent {
  key: string;
  name: string;
  description: string;
  kind: AgentKind;
  defaultModel: string;
  modelOverride: string | null;
  model: string;
  wholePr: boolean;
  alwaysRun: boolean;
  enabled: boolean;
  runs: number;
  failed: number;
  findings: number;
  costUsd: number;
}

export interface PromptVersion {
  id: number;
  version: number;
  body: string;
  active: boolean;
  source: 'shipped' | 'manual';
  notes: string | null;
  activatedAt: string | null;
  createdAt: string;
}

export interface PromptEvent {
  id: number;
  event: 'created' | 'activated' | 'enabled' | 'disabled' | 'model';
  detail: string | null;
  at: string;
}

export const kindLabel: Record<AgentKind, string> = {
  triage: 'Picks the specialists',
  specialist: 'Specialist',
  summary: 'Writes the summary',
};

/** The agent's state in a word, for its row. */
export function agentState(agent: Pick<Agent, 'enabled' | 'alwaysRun'>): { label: string; tone: Tone } {
  if (agent.alwaysRun) return { label: 'Always runs', tone: 'success' };
  return agent.enabled ? { label: 'On', tone: 'success' } : { label: 'Off', tone: 'neutral' };
}

/** The agent's line: model, and its last 30 days. */
export function agentLine(agent: Agent): string {
  const parts = [agent.modelOverride ? `${agent.model} (default ${agent.defaultModel})` : agent.model];
  if (agent.wholePr) parts.push('Reads the whole pull request');
  if (agent.runs) {
    parts.push(agent.runs === 1 ? '1 run in 30 days' : `${agent.runs} runs in 30 days`);
    if (agent.failed) parts.push(`${agent.failed} failed`);
  }
  return parts.join(' · ');
}

export const eventLabel: Record<PromptEvent['event'], string> = {
  created: 'Saved',
  activated: 'Activated',
  enabled: 'Turned on',
  disabled: 'Turned off',
  model: 'Model changed',
};

export function versionLine(version: PromptVersion, now?: Date): string {
  const parts = [
    version.source === 'shipped' ? 'Shipped with Anaya' : 'Written here',
    formatRelative(version.createdAt, now),
  ];
  if (version.notes) parts.push(version.notes);
  return parts.join(' · ');
}
