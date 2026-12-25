// Repositories: the shared list Reviews and Missions work on, and how gh reads in Settings.

import type { Tone } from '@anaya/ui';
import { formatRelative } from '../lib/format.ts';

export type Visibility = 'public' | 'private' | 'internal';
export type IssueComments = 'milestones' | 'minimal' | 'off';
export type CliTrust = 'auto' | 'approval' | 'off';
export type RepoFilter = 'all' | 'ready' | 'attention' | 'off';

export interface Repository {
  id: number;
  owner: string;
  name: string;
  fullName: string;
  description: string | null;
  defaultBranch: string;
  visibility: Visibility | null;
  archived: boolean;
  disabled: boolean;
  canPush: boolean;
  enabled: boolean;
  autoReview: boolean;
  localPath: string | null;
  issueComments: IssueComments | null;
  cliTrust: CliTrust | null;
  effectiveIssueComments: IssueComments;
  effectiveCliTrust: CliTrust;
  source: 'github' | 'manual';
  url: string;
  pushedAt: string | null;
  syncedAt: string | null;
}

export interface Lesson {
  id: number;
  text: string;
  source: string;
  hits: number;
  updatedAt: string;
}

export interface LastSync {
  at: string;
  added: number;
  updated: number;
  error: string | null;
}

/** What the repository screens know about gh, from the last probe. */
export interface GithubSummary {
  checked: boolean;
  login: string | null;
  error: string | null;
  missingScopes: string[];
}

export interface Bucket {
  limit: number;
  remaining: number;
  used: number;
  reset: string;
}

export interface GithubStatus {
  checked_at: string;
  version: string | null;
  login: string | null;
  scopes: string[] | null;
  missing_scopes: string[];
  rate: { core: Bucket; graphql: Bucket | null; search: Bucket | null } | null;
  error: string | null;
  token_from_env: boolean;
}

export const visibilityLabel: Record<Visibility, string> = {
  public: 'Public',
  private: 'Private',
  internal: 'Internal',
};

export const issueCommentsLabel: Record<IssueComments, string> = {
  milestones: 'At each milestone',
  minimal: 'Start and end only',
  off: 'Never',
};

export const cliTrustLabel: Record<CliTrust, string> = {
  auto: 'Run on their own',
  approval: 'Ask first',
  off: 'Never run',
};

export const filterLabel: Record<RepoFilter, string> = {
  all: 'All',
  ready: 'Ready',
  attention: 'Needs you',
  off: 'Off',
};

type StateFields = Pick<Repository, 'archived' | 'disabled' | 'canPush' | 'enabled' | 'localPath'>;

/** The one state a repository shows: why it can't be used, else whether it has a checkout. */
export function repoState(repo: StateFields): { label: string; tone: Tone } {
  if (repo.archived) return { label: 'Archived', tone: 'neutral' };
  if (repo.disabled) return { label: 'Disabled on GitHub', tone: 'critical' };
  if (!repo.canPush) return { label: 'Read only', tone: 'warning' };
  if (!repo.enabled) return { label: 'Off', tone: 'neutral' };
  if (!repo.localPath) return { label: 'No checkout', tone: 'info' };
  return { label: 'Ready', tone: 'success' };
}

/** Which filter a repository falls under. Archived and off ones count as off. */
export function repoGroup(repo: StateFields): Exclude<RepoFilter, 'all'> {
  if (repo.archived || !repo.enabled) return 'off';
  if (repo.disabled || !repo.canPush || !repo.localPath) return 'attention';
  return 'ready';
}

/** The repositories under a filter whose name or description holds the search. */
export function filterRepos<T extends StateFields & Pick<Repository, 'fullName' | 'description'>>(
  repos: T[],
  filter: RepoFilter,
  search = '',
): T[] {
  const needle = search.trim().toLowerCase();
  return repos.filter(
    (repo) =>
      (filter === 'all' || repoGroup(repo) === filter) &&
      (!needle || repo.fullName.toLowerCase().includes(needle) || (repo.description ?? '').toLowerCase().includes(needle)),
  );
}

/** How many repositories fall under each filter. */
export function countRepos(repos: StateFields[]): Record<RepoFilter, number> {
  const counts: Record<RepoFilter, number> = { all: repos.length, ready: 0, attention: 0, off: 0 };
  for (const repo of repos) counts[repoGroup(repo)] += 1;
  return counts;
}

function isClosed(visibility: Visibility | null): boolean {
  return visibility === 'private' || visibility === 'internal';
}

/** What automatic issue comments mean for a repository: milestones when private or internal. */
export function autoComments(repo: Pick<Repository, 'visibility'>): IssueComments {
  return isClosed(repo.visibility) ? 'milestones' : 'minimal';
}

/** What automatic command trust means: run alone when private or internal, else ask first. */
export function autoTrust(repo: Pick<Repository, 'visibility'>): CliTrust {
  return isClosed(repo.visibility) ? 'auto' : 'approval';
}

/** The facts line under a repository's name. */
export function factsLine(
  repo: Pick<Repository, 'visibility' | 'defaultBranch' | 'pushedAt' | 'source'>,
  now: Date = new Date(),
): string {
  return [
    repo.visibility ? visibilityLabel[repo.visibility] : null,
    repo.defaultBranch,
    repo.pushedAt ? `Pushed ${formatRelative(repo.pushedAt, now)}` : null,
    repo.source === 'manual' ? 'Added by hand' : null,
  ]
    .filter(Boolean)
    .join(' · ');
}

/** What the last sync did, in one line. */
export function syncLine(sync: LastSync | null, now: Date = new Date()): string {
  if (!sync) return 'Not synced with GitHub yet.';
  const when = formatRelative(sync.at, now);
  if (sync.error) return `The last sync (${when}) failed: ${sync.error}`;
  const added = sync.added === 1 ? '1 new' : `${sync.added} new`;
  return `Synced ${when}: ${added}, ${sync.updated} refreshed.`;
}

/** A banner for the repository screens when gh can't be used, or null when it can. */
export function githubProblem(github: GithubSummary): string | null {
  if (!github.checked) return null;
  if (github.error) return github.error;
  if (github.missingScopes.length) return `The GitHub token is missing ${listOf(github.missingScopes)}.`;
  return null;
}

/** A rate-limit bucket as "4,990 of 5,000 left". */
export function bucketLine(bucket: Pick<Bucket, 'limit' | 'remaining'>): string {
  const number = new Intl.NumberFormat('en');
  return `${number.format(bucket.remaining)} of ${number.format(bucket.limit)} left`;
}

/** A bucket's tone: a warning under a fifth left, critical when empty. */
export function bucketTone(bucket: Pick<Bucket, 'limit' | 'remaining'>): Tone {
  if (bucket.remaining <= 0) return 'critical';
  if (bucket.limit > 0 && bucket.remaining / bucket.limit < 0.2) return 'warning';
  return 'success';
}

/** Each required scope and whether the token has it. Unknown when the token lists no scopes. */
export function scopeRows(
  required: string[],
  status: Pick<GithubStatus, 'scopes' | 'missing_scopes'>,
): { scope: string; state: 'granted' | 'missing' | 'unknown' }[] {
  return required.map((scope) => ({
    scope,
    state: status.scopes === null ? 'unknown' : status.missing_scopes.includes(scope) ? 'missing' : 'granted',
  }));
}

/** "a", "a and b", "a, b and c". */
export function listOf(items: string[]): string {
  if (items.length <= 1) return items.join('');
  return `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}

/** Where a lesson came from, in the owner's words. Missions store theirs as `campaign`. */
export function lessonSource(source: string): string {
  return source === 'campaign' ? 'From a mission' : source;
}
