// Campaigns: one GitHub issue becomes one pull request, built by a team of agents. How a
// campaign's status, its tasks, its cards and its spend read, and what the owner may do.

import type { SymbolHue, Tone } from '@anaya/ui';
import { formatRelative } from '../lib/format.ts';
import { formatUsd } from './claude.ts';

export type CampaignStatus =
  | 'awaiting_approval'
  | 'intake'
  | 'interviewing'
  | 'plan_review'
  | 'refining'
  | 'awaiting_plan_approval'
  | 'running'
  | 'merging'
  | 'branch_review'
  | 'ready_for_review'
  | 'paused'
  | 'completed'
  | 'aborted'
  | 'failed'
  | 'closed'
  | 'no_changes'
  | 'superseded';

export type TaskStatus =
  'queued' | 'in_progress' | 'qa' | 'needs_revision' | 'blocked' | 'held' | 'merged' | 'failed' | 'concluded';

export type CardKind =
  | 'message'
  | 'question'
  | 'plan_approval'
  | 'change_confirm'
  | 'proposal'
  | 'task_stuck'
  | 'untested'
  | 'ci_approval'
  | 'env_fault'
  | 'partial_delivery'
  | 'budget'
  | 'pr_ready'
  | 'failed';

export type CardStatus = 'info' | 'open' | 'answered' | 'withdrawn';
export type Member = 'owner' | 'pm' | 'lead' | 'engineer' | 'qa' | 'devops' | 'system';
export type CampaignFilter = 'all' | 'active' | 'finished';

export interface Campaign {
  id: number;
  label: string;
  repo: string;
  source: 'owner' | 'issue_watch';
  issueUrl: string;
  issueNumber: number;
  issueTitle: string;
  baseBranch: string;
  featureBranch: string;
  status: CampaignStatus;
  pausedFrom: CampaignStatus | null;
  callsCap: number;
  callsUsed: number;
  forecastUsd: number | null;
  spendUsd: number;
  umbrellaPrUrl: string | null;
  reviewId: number | null;
  feedbackRounds: number;
  lastError: string | null;
  reengagedFromId: number | null;
  reengagedAsId: number | null;
  limitUntil: string | null;
  approvedAt: string | null;
  engagedAt: string | null;
  finishedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** A row of the list, with its task totals. */
export interface CampaignRow extends Campaign {
  tasks: number;
  tasksDone: number;
}

export interface CardOption {
  id: string;
  label: string;
  /** Asks for words with the tap, at least this many characters. */
  text?: number;
  destructive: boolean;
}

export interface Card {
  id: number;
  taskId: number | null;
  kind: CardKind;
  author: Member;
  body: string;
  options: CardOption[];
  recommended: string | null;
  status: CardStatus;
  answer: string | null;
  pinned: boolean;
  createdAt: string;
  answeredAt: string | null;
}

export interface Annotation {
  kind: string;
  text: string;
  at: string;
}

export interface LaneResult {
  files: string[];
  tests: { mode: 'full' | 'related' | 'compile' | 'none'; failed: string[]; known: string[] };
  summary: string;
}

export interface Task {
  id: number;
  number: number;
  title: string;
  kind: 'build' | 'investigation';
  stack: string | null;
  status: TaskStatus;
  brief: { what: string; why: string; how: string };
  briefVersion: number;
  scope: string[];
  dependsOn: number[];
  attempts: number;
  maxAttempts: number;
  qaAttempts: number;
  costUsd: number;
  engineerBranch: string | null;
  engineerPrNumber: number | null;
  headSha: string | null;
  mergeSha: string | null;
  lastReport: string | null;
  lastError: string | null;
  feedbackRound: number | null;
  notes: Annotation[];
  result: LaneResult | null;
}

export interface LogEvent {
  id: number;
  taskId: number | null;
  actor: Member;
  group: 'status' | 'plan' | 'build' | 'github' | 'cards' | 'budget';
  problem: boolean;
  text: string;
  at: string;
}

export interface Feedback {
  id: number;
  round: number;
  source: 'review' | 'comment' | 'thread';
  author: string;
  body: string;
  path: string | null;
  line: number | null;
  url: string | null;
  status: 'new' | 'fixing' | 'answered' | 'fixed' | 'skipped' | 'failed';
  disposition: 'code' | 'explain' | 'skip' | null;
  reply: string | null;
}

export const statusLabel: Record<CampaignStatus, string> = {
  awaiting_approval: 'Proposed',
  intake: 'Reading the issue',
  interviewing: 'Questions for you',
  plan_review: 'Lead reviews the plan',
  refining: 'PM rewrites the plan',
  awaiting_plan_approval: 'Plan waits for you',
  running: 'Building',
  merging: 'Opening the pull request',
  branch_review: 'Reviewing the pull request',
  ready_for_review: 'Ready for you',
  paused: 'Paused',
  completed: 'Completed',
  aborted: 'Stopped',
  failed: 'Failed',
  closed: 'Closed',
  no_changes: 'Nothing to change',
  superseded: 'Replaced',
};

const finished: CampaignStatus[] = ['completed', 'aborted', 'failed', 'closed', 'no_changes', 'superseded'];
const waiting: CampaignStatus[] = ['awaiting_approval', 'interviewing', 'awaiting_plan_approval', 'ready_for_review'];

export function isFinished(status: CampaignStatus): boolean {
  return finished.includes(status);
}

export function isActive(status: CampaignStatus): boolean {
  return status !== 'awaiting_approval' && !isFinished(status);
}

export function statusTone(status: CampaignStatus): Tone {
  if (status === 'failed') return 'critical';
  if (status === 'completed') return 'success';
  if (waiting.includes(status) || status === 'paused') return 'warning';
  if (isActive(status)) return 'info';
  return 'neutral';
}

export function statusHue(status: CampaignStatus): SymbolHue {
  const tone = statusTone(status);
  if (tone === 'critical') return 'red';
  if (tone === 'success') return 'green';
  if (tone === 'neutral') return 'gray';
  return 'purple';
}

export const filterLabel: Record<CampaignFilter, string> = {
  all: 'All',
  active: 'Active',
  finished: 'Finished',
};

export function inFilter(status: CampaignStatus, filter: CampaignFilter): boolean {
  if (filter === 'active') return isActive(status);
  if (filter === 'finished') return isFinished(status);
  return status !== 'awaiting_approval';
}

export function countCampaigns(rows: Pick<Campaign, 'status'>[]): Record<CampaignFilter, number> {
  const count = (filter: CampaignFilter) => rows.filter((row) => inFilter(row.status, filter)).length;
  return { all: count('all'), active: count('active'), finished: count('finished') };
}

/** Campaigns in the filter whose repository, issue or label match the search. `#12` finds issue 12. */
export function filterCampaigns<T extends Pick<Campaign, 'status' | 'repo' | 'issueNumber' | 'issueTitle' | 'label'>>(
  rows: T[],
  filter: CampaignFilter,
  search: string,
): T[] {
  const query = search.trim().toLowerCase();
  const number = /^#(\d+)$/.exec(query);
  return rows.filter((row) => {
    if (!inFilter(row.status, filter)) return false;
    if (!query) return true;
    if (number) return row.issueNumber === Number(number[1]);
    return [row.repo, row.issueTitle, row.label].some((text) => text.toLowerCase().includes(query));
  });
}

export const taskLabel: Record<TaskStatus, string> = {
  queued: 'Queued',
  in_progress: 'Building',
  qa: 'QA checks it',
  needs_revision: 'Fixing what QA found',
  blocked: 'Blocked',
  held: 'Waits for you',
  merged: 'Merged',
  failed: 'Failed',
  concluded: 'Concluded',
};

export const taskTone: Record<TaskStatus, Tone> = {
  queued: 'neutral',
  in_progress: 'info',
  qa: 'info',
  needs_revision: 'info',
  blocked: 'warning',
  held: 'warning',
  merged: 'success',
  failed: 'critical',
  concluded: 'success',
};

export const memberLabel: Record<Member, string> = {
  owner: 'You',
  pm: 'PM',
  lead: 'Lead',
  engineer: 'Engineer',
  qa: 'QA',
  devops: 'DevOps',
  system: 'Anaya',
};

/** The row's line: issue, repository, tasks and when. */
export function campaignLine(
  row: Pick<CampaignRow, 'repo' | 'issueNumber' | 'createdAt' | 'source'> &
    Partial<Pick<CampaignRow, 'tasks' | 'tasksDone'>>,
  now?: Date,
): string {
  const parts = [`${row.repo}#${row.issueNumber}`];
  if (row.tasks) parts.push(`${row.tasksDone ?? 0} of ${row.tasks} tasks done`);
  parts.push(formatRelative(row.createdAt, now));
  if (row.source === 'issue_watch') parts.push('Picked up by the issue watch');
  return parts.join(' · ');
}

/** What the campaign spent, against its forecast and its call cap. */
export function spendLine(campaign: Pick<Campaign, 'spendUsd' | 'forecastUsd' | 'callsUsed' | 'callsCap'>): string {
  const parts = [
    campaign.forecastUsd
      ? `${formatUsd(campaign.spendUsd)} of about ${formatUsd(campaign.forecastUsd)}`
      : formatUsd(campaign.spendUsd),
    `${campaign.callsUsed} of ${campaign.callsCap} calls`,
  ];
  return parts.join(' · ');
}

/** Whether the spend runs past the forecast by half or more. */
export function overrun(campaign: Pick<Campaign, 'spendUsd' | 'forecastUsd'>): boolean {
  return !!campaign.forecastUsd && campaign.spendUsd >= campaign.forecastUsd * 1.5;
}

/** What the owner may do with a campaign in its status. */
export function actions(campaign: Pick<Campaign, 'status' | 'reengagedAsId' | 'umbrellaPrUrl'>) {
  const status = campaign.status;
  const holdable = [
    'intake',
    'interviewing',
    'plan_review',
    'refining',
    'awaiting_plan_approval',
    'running',
    'branch_review',
  ];
  return {
    engage: status === 'awaiting_approval',
    dismiss: status === 'awaiting_approval',
    hold: holdable.includes(status),
    resume: status === 'paused',
    abort: isActive(status),
    reengage: ['aborted', 'failed', 'closed'].includes(status) && !campaign.reengagedAsId,
    retryFinalize: status === 'merging' || (status === 'failed' && !campaign.umbrellaPrUrl),
    sweep: status === 'ready_for_review' && !!campaign.umbrellaPrUrl,
    raiseCap: isActive(status),
    chat: !isFinished(status),
  };
}

/** Whether a link is a GitHub issue link the server will take. */
export function isIssueUrl(url: string): boolean {
  return /^https?:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/issues\/\d+\/?$/.test(url.trim());
}

/** The chat's pinned card first: the plan approval while it is open. */
export function pinned(cards: Card[]): Card | null {
  return cards.find((card) => card.pinned && card.status === 'open') ?? null;
}

/** What an answered card says under it. */
export function answerLine(card: Pick<Card, 'status' | 'answer' | 'options'>): string | null {
  if (card.status === 'withdrawn') return 'No longer needed.';
  if (card.status !== 'answered' || !card.answer) return null;
  const option = card.options.find((choice) => choice.id === card.answer);
  return `You chose: ${option ? option.label : card.answer}`;
}

/** How many characters an option asks for, or none. */
export function textNeeded(option: Pick<CardOption, 'text'>): number {
  return option.text ?? 0;
}

/** A task's line: kind, attempts, cost and what it depends on. */
export function taskLine(task: Pick<Task, 'kind' | 'attempts' | 'costUsd' | 'dependsOn'>): string {
  const parts: string[] = [task.kind === 'investigation' ? 'Investigation' : 'Build'];
  if (task.attempts) parts.push(task.attempts === 1 ? '1 attempt' : `${task.attempts} attempts`);
  if (task.costUsd > 0) parts.push(formatUsd(task.costUsd));
  if (task.dependsOn.length) parts.push(`After ${task.dependsOn.map((number) => `T${number}`).join(', ')}`);
  return parts.join(' · ');
}

/** What the tests a lane ran say, in a line. */
export function testsLine(result: LaneResult): string {
  const mode = {
    full: 'The whole suite ran',
    related: 'The related tests ran',
    compile: 'It only compiled',
    none: 'No tests ran',
  }[result.tests.mode];
  const parts = [mode];
  if (result.tests.failed.length) parts.push(`${result.tests.failed.length} failed`);
  if (result.tests.known.length) parts.push(`${result.tests.known.length} already failed before`);
  return parts.join(' · ');
}

export const logGroups = ['all', 'status', 'plan', 'build', 'github', 'cards', 'budget'] as const;
export type LogGroup = (typeof logGroups)[number];

export const logGroupLabel: Record<LogGroup, string> = {
  all: 'Everything',
  status: 'Status',
  plan: 'Plan',
  build: 'Build',
  github: 'GitHub',
  cards: 'Cards',
  budget: 'Budget',
};

export function filterLog<T extends Pick<LogEvent, 'group'>>(events: T[], group: LogGroup): T[] {
  return group === 'all' ? events : events.filter((event) => event.group === group);
}

export const feedbackLabel: Record<Feedback['status'], string> = {
  new: 'New',
  fixing: 'Being fixed',
  answered: 'Answered',
  fixed: 'Fixed',
  skipped: 'Skipped',
  failed: 'Failed',
};

export const feedbackTone: Record<Feedback['status'], Tone> = {
  new: 'warning',
  fixing: 'info',
  answered: 'success',
  fixed: 'success',
  skipped: 'neutral',
  failed: 'critical',
};

// Settings.

export interface CampaignSettings {
  issue_watch: boolean;
  issue_max_age_days: number;
  max_lanes: number;
  calls_cap: number;
  feedback_auto_rounds: number;
}

export interface Choice {
  id: string;
  label: string;
}

const choices = (values: number[], label: (value: number) => string): Choice[] =>
  values.map((value) => ({ id: String(value), label: label(value) }));

export const ageItems = choices([3, 7, 14, 30, 60], (days) => `Opened in the last ${days} days`);
export const laneItems = choices([1, 2, 3, 4, 6, 8], (count) =>
  count === 1 ? 'One task at a time' : `${count} tasks at once`,
);
export const capItems = choices([25, 50, 100, 200, 500], (count) => `${count} Claude calls`);
export const roundItems = choices([0, 1, 2, 3, 5, 10], (count) =>
  count === 0 ? 'Only when I ask' : count === 1 ? 'Once by itself' : `Up to ${count} times by itself`,
);
