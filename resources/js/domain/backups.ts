import type { DotTone } from '@anaya/ui';
import { formatDuration } from '../lib/format.ts';

export type RunKind = 'backup' | 'restore';
export type RunStatus = 'queued' | 'running' | 'ok' | 'partial' | 'failed';
export type Tier = 'hourly' | 'daily' | 'monthly';
export type DriveStatus = 'unconfigured' | 'unlinked' | 'offline' | 'online';

export interface Run {
  id: number;
  kind: RunKind;
  trigger: 'cli' | 'schedule' | 'panel';
  status: RunStatus;
  stale: 'abandoned' | 'stalled' | null;
  step: string | null;
  archive: string | null;
  sizeBytes: number | null;
  local: boolean | null;
  drive: boolean | null;
  log: string[];
  error: string | null;
  startedAt: string | null;
  finishedAt: string | null;
  createdAt: string;
}

export interface Archive {
  name: string;
  at: string;
  size: number;
  local: boolean;
  drive: boolean;
  preRestore: boolean;
  tiers: Tier[];
}

export interface Drive {
  status: DriveStatus;
  reason: string | null;
  linkedAt: string | null;
  folder: string;
}

/** Hours after which the newest Drive copy counts as stale. */
export const STALE_HOURS = 3;

export function isLive(run: Run): boolean {
  return (run.status === 'running' || run.status === 'queued') && run.stale === null;
}

export function runLabel(run: Run): string {
  if (run.stale === 'abandoned') return 'Stopped responding';
  if (run.stale === 'stalled') return 'Never started';
  switch (run.status) {
    case 'queued':
      return 'Starting';
    case 'running':
      return 'Running';
    case 'ok':
      return run.kind === 'restore' ? 'Restored' : 'Done';
    case 'partial':
      return 'Local only';
    case 'failed':
      return 'Failed';
  }
}

export function runTone(run: Run): DotTone {
  if (run.stale) return 'warning';
  switch (run.status) {
    case 'ok':
      return 'success';
    case 'partial':
      return 'warning';
    case 'failed':
      return 'critical';
    default:
      return 'info';
  }
}

const triggerWord = { cli: 'from the command line', schedule: 'on schedule', panel: 'from this page' };

/** "Backup on schedule · 2 min" */
export function runLine(run: Run, now: Date): string {
  const kind = run.kind === 'restore' ? 'Restore' : 'Backup';
  const start = run.startedAt ?? run.createdAt;
  const end = run.finishedAt ? new Date(run.finishedAt) : now;
  const took = formatDuration(Math.max(0, (end.getTime() - new Date(start).getTime()) / 1000));
  return `${kind} ${triggerWord[run.trigger]} · ${took}`;
}

/** A step name as a person would say it. */
export function stepLabel(step: string): string {
  const known: Record<string, string> = {
    dump: 'Dumping the database',
    archive: 'Sealing the archive',
    drive: 'Copying to Google Drive',
    retention: 'Clearing old archives',
    decrypt: 'Opening the archive',
    validate: 'Checking the archive',
    snapshot: 'Taking a snapshot first',
    import: 'Replacing the database',
    files: 'Replacing stored files',
    env: 'Merging .env',
    migrate: 'Updating the database',
    lock: 'Waiting for another run',
    queue: 'Waiting to start',
  };
  if (step.startsWith('drive retry')) return `Retrying Google Drive (${step.replace('drive retry ', 'attempt ')})`;
  return known[step] ?? step;
}

export const tierLabel: Record<Tier, string> = { hourly: 'Hourly', daily: 'Daily', monthly: 'Monthly' };

/** "Hourly · Daily", "Before a restore", or "Expires next sweep". */
export function tiersLine(archive: Archive): string {
  if (archive.preRestore) return 'Snapshot before a restore';
  if (archive.tiers.length === 0) return 'Goes at the next sweep';
  return archive.tiers.map((tier) => tierLabel[tier]).join(' · ');
}

export function whereLine(archive: Archive): string {
  if (archive.local && archive.drive) return 'On this server and Drive';
  return archive.local ? 'On this server only' : 'On Drive only';
}

export function offsiteTone(lastOffsite: string | null, now: Date): DotTone {
  if (!lastOffsite) return 'warning';
  const hours = (now.getTime() - new Date(lastOffsite).getTime()) / 3_600_000;
  return hours < STALE_HOURS ? 'success' : 'warning';
}

export const driveTitle: Record<DriveStatus, string> = {
  online: 'Google Drive is linked',
  offline: 'Google Drive is offline',
  unlinked: 'Google Drive isn\u2019t linked',
  unconfigured: 'Google Drive isn\u2019t set up',
};

export function driveDetail(drive: Drive): string {
  switch (drive.status) {
    case 'online':
      return `Archives land in the \u201c${drive.folder}\u201d folder. Anaya sees only the files it made.`;
    case 'offline':
      return `${drive.reason ?? 'Google refused the link.'} Backups still land on this server; link Drive again to resume offsite copies.`;
    case 'unlinked':
      return 'Backups stay on this server until you link a Google account.';
    case 'unconfigured':
      return 'Set BACKUP_GDRIVE_CLIENT_ID and BACKUP_GDRIVE_CLIENT_SECRET on the server to add an offsite copy.';
  }
}

export interface LogEntry {
  time: string;
  /** A step starts a phase; a note records something inside it. */
  kind: 'step' | 'note';
  text: string;
}

/** Parses "HH:MM:SS step" and "HH:MM:SS   note" lines. */
export function parseLog(lines: string[]): LogEntry[] {
  return lines.flatMap((line): LogEntry[] => {
    const match = /^(\d\d:\d\d:\d\d) ( {2})?(.*)$/.exec(line);
    if (!match) return [];
    const [, time = '', note, text = ''] = match;
    return note
      ? [{ time, kind: 'note' as const, text: text.trim() }]
      : [{ time, kind: 'step' as const, text: stepLabel(text) }];
  });
}

export const driveShort: Record<DriveStatus, string> = {
  online: 'Linked',
  offline: 'Offline',
  unlinked: 'Not linked',
  unconfigured: 'Not set up',
};
