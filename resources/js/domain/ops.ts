// Ops: how a queued job's attempt reads.

import type { Tone } from '@anaya/ui';

export type JobStatus = 'succeeded' | 'failed' | 'retrying' | 'released' | 'deleted' | 'missing_models';

export const statusLabel: Record<JobStatus, string> = {
  succeeded: 'Done',
  failed: 'Failed',
  retrying: 'Retrying',
  released: 'Waiting',
  deleted: 'Dropped',
  missing_models: 'Record gone',
};

export const statusTone: Record<JobStatus, Tone> = {
  succeeded: 'success',
  failed: 'critical',
  retrying: 'warning',
  released: 'neutral',
  deleted: 'neutral',
  missing_models: 'neutral',
};

/** "850 ms", "4.2 s", "3 min 5 s". */
export function formatMs(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${seconds.toFixed(seconds < 10 ? 1 : 0)} s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} min ${Math.round(seconds - minutes * 60)} s`;
}
