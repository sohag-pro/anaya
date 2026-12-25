// Watcher: how its runs and settings read on Settings > Reviews and the Reviews list.

import type { Tone } from '@anaya/ui';

export interface WatcherValues {
  enabled: boolean;
  skip_drafts: boolean;
  max_age_days: number;
  debounce_minutes: number;
  max_running: number;
  daily_cap: number;
}

export interface WatcherRun {
  id: number;
  startedAt: string;
  finishedAt: string | null;
  reposScanned: number;
  prsSeen: number;
  started: number;
  skippedDraft: number;
  skippedAge: number;
  skippedSeen: number;
  skippedCap: number;
  errors: number;
  note: string | null;
}

export interface Choice {
  id: string;
  label: string;
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

function choices(values: number[], label: (value: number) => string): Choice[] {
  return values.map((value) => ({ id: String(value), label: label(value) }));
}

export const ageItems = choices([1, 2, 3, 7, 14, 30], (days) =>
  days === 1 ? 'Opened in the last day' : `Opened in the last ${days} days`,
);
export const debounceItems = choices([0, 15, 30, 60, 240], (minutes) =>
  minutes === 0
    ? 'Review every push'
    : `Wait ${minutes < 60 ? `${minutes} minutes` : plural(minutes / 60, 'hour', 'hours')} between reviews`,
);
export const runningItems = choices([1, 2, 3, 5, 10], (count) => `${plural(count, 'review', 'reviews')} at once`);
export const dailyItems = choices([5, 10, 20, 50, 100], (count) => `${plural(count, 'review', 'reviews')} a day`);

/** The choices, with the saved value added when it isn't one of them. */
export function withValue(items: Choice[], value: number, label: (value: number) => string): Choice[] {
  return items.some((item) => item.id === String(value))
    ? items
    : [...items, { id: String(value), label: label(value) }];
}

/** What one run did, in a line. */
export function runLine(run: WatcherRun): string {
  if (!run.finishedAt) return 'Looking now';
  if (run.reposScanned === 0 && run.errors === 0) return run.note ? 'Held back' : 'No repositories watched';
  const parts = [
    `Read ${plural(run.reposScanned, 'repository', 'repositories')}, ${plural(run.prsSeen, 'pull request', 'pull requests')}`,
  ];
  parts.push(run.started ? `started ${run.started}` : 'started none');
  const skipped = [
    run.skippedSeen ? `${run.skippedSeen} seen` : null,
    run.skippedDraft ? plural(run.skippedDraft, 'draft', 'drafts') : null,
    run.skippedAge ? `${run.skippedAge} too old` : null,
    run.skippedCap ? `${run.skippedCap} over the cap` : null,
  ].filter((part): part is string => part !== null);
  if (skipped.length) parts.push(`skipped ${skipped.join(', ')}`);
  return parts.join(' · ');
}

export function runTone(run: WatcherRun): Tone {
  if (!run.finishedAt) return 'info';
  if (run.errors) return 'critical';
  if (run.note) return 'warning';
  return run.started ? 'success' : 'neutral';
}

export function runLabel(run: WatcherRun): string {
  if (!run.finishedAt) return 'Running';
  if (run.errors) return run.errors === 1 ? '1 error' : `${run.errors} errors`;
  if (run.note) return 'Held';
  return run.started ? `${run.started} started` : 'Nothing new';
}

/** The Reviews list's note on how reviews start. `watching` is null while the watcher is off. */
export function startLine(gate: boolean, watching: number | null): string {
  const start = gate
    ? 'New reviews wait for your approval unless you start them yourself.'
    : 'Reviews start straight away.';
  const watch =
    watching === null
      ? 'The watcher is off.'
      : watching === 0
        ? 'The watcher is on, but no repository is set to auto review.'
        : `The watcher picks up new pull requests in ${plural(watching, 'repository', 'repositories')}.`;
  return `${start} ${watch} Change this in Settings.`;
}
