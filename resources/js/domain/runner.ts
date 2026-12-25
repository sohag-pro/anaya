import type { Tone } from '@anaya/ui';

export type EnvState = 'none' | 'queued' | 'provisioning' | 'ready' | 'repairing' | 'stopped' | 'destroyed' | 'failed';
export type RecipeSource = 'base' | 'generated' | 'repaired';
export type RunOutcome = 'running' | 'passed' | 'failed' | 'error';
export type OrphanReason = 'owner_missing' | 'owner_done' | 'idle_ttl' | 'unlabelled' | 'lane_dead';
export type EnvAction = 'arm' | 'stop' | 'restart' | 'destroy';

export interface Toolchain {
  php: string | null;
  node: string | null;
}

export interface Environment {
  id: number;
  repositoryId: number;
  repository: string | null;
  campaignId: number | null;
  project: string;
  state: EnvState;
  stateLabel: string;
  image: string | null;
  source: RecipeSource | null;
  toolchain: Toolchain | null;
  services: string[];
  slots: string[];
  lastError: string | null;
  repairAttempts: number;
  startedAt: string | null;
  stoppedAt: string | null;
  lastExecAt: string | null;
}

export interface Run {
  id: number;
  environmentId: number;
  repositoryId: number;
  repository?: string | null;
  slot: string;
  command: string;
  purpose: string;
  outcome: RunOutcome;
  exitCode: number | null;
  durationMs: number | null;
  outputTail: string | null;
  error: string | null;
  startedAt: string;
  finishedAt: string | null;
}

export interface ContainerRow {
  id: string;
  name: string;
  image: string;
  status: string;
  health: string | null;
  project: string | null;
  service: string | null;
  cpu: number | null;
  mem: number | null;
  environment_id: number | null;
  orphan: OrphanReason | null;
}

export interface Health {
  reachable: boolean;
  podman_version: string | null;
  cpu_pct: number | null;
  mem_used: number | null;
  mem_total: number | null;
  disk_used: number | null;
  disk_total: number | null;
  running: number;
  error: string | null;
}

export interface Snapshot {
  at: string;
  health: Health;
  disk: { used: number; total: number; pct: number } | null;
  containers: ContainerRow[];
  error: string | null;
}

export interface ReapSummary {
  at: string | null;
  reachable: boolean;
  torn_down: string[];
  idle_stopped: string[];
  orphans: string[];
  images_removed: string[];
  housekeeping_deferred: boolean;
  disk_pct: number | null;
  errors: string[];
}

export interface Setup {
  enabled: boolean;
  configured: boolean;
  missing: string[];
  host: string | null;
  user: string;
  maxRunning: number;
  idleStopMinutes: number;
}

export interface Panel {
  enabled: boolean;
  environment: Environment | null;
  runs: Run[];
}

export const envTone: Record<EnvState, Tone> = {
  none: 'neutral',
  queued: 'info',
  provisioning: 'info',
  ready: 'success',
  repairing: 'warning',
  stopped: 'neutral',
  destroyed: 'neutral',
  failed: 'critical',
};

export const sourceLabel: Record<RecipeSource, string> = {
  base: 'Committed recipe',
  generated: 'Generated recipe',
  repaired: 'Repaired recipe',
};

export const outcomeLabel: Record<RunOutcome, string> = {
  running: 'Running',
  passed: 'Passed',
  failed: 'Failed',
  error: 'Runner error',
};

export const outcomeTone: Record<RunOutcome, Tone> = {
  running: 'info',
  passed: 'success',
  failed: 'critical',
  error: 'warning',
};

export const orphanLabel: Record<OrphanReason, string> = {
  owner_missing: 'Owner gone',
  owner_done: 'Owner finished',
  idle_ttl: 'Idle too long',
  unlabelled: 'No owner label',
  lane_dead: 'Lane session ended',
};

export const actionLabel: Record<EnvAction, string> = {
  arm: 'Build',
  stop: 'Stop',
  restart: 'Restart',
  destroy: 'Destroy',
};

const busy: EnvState[] = ['queued', 'provisioning', 'repairing'];

/** The actions the server takes in this state, in the order they are offered. */
export function actionsFor(state: EnvState): EnvAction[] {
  if (busy.includes(state)) return [];
  const actions: EnvAction[] = ['arm'];
  if (state === 'ready') actions.push('restart', 'stop');
  if (state !== 'destroyed' && state !== 'none') actions.push('destroy');
  return actions;
}

/** "Build" for a first build, "Rebuild" once it has been built. */
export function armLabel(state: EnvState): string {
  return state === 'none' || state === 'destroyed' ? 'Build' : 'Rebuild';
}

export function toolchainText(toolchain: Toolchain | null): string | null {
  if (!toolchain) return null;
  const parts = [toolchain.php ? `PHP ${toolchain.php}` : null, toolchain.node ? `Node ${toolchain.node}` : null];
  const text = parts.filter(Boolean).join(' · ');
  return text || null;
}

/** One line about the recipe: where it came from, the toolchain and the services. */
export function recipeLine(env: Environment): string {
  return [
    env.source ? sourceLabel[env.source] : null,
    toolchainText(env.toolchain),
    env.services.length ? `With ${env.services.join(', ')}` : null,
  ]
    .filter(Boolean)
    .join(' · ');
}

export function containerTone(row: ContainerRow): Tone {
  if (row.orphan) return 'warning';
  if (row.status !== 'running') return 'neutral';
  if (row.health === 'unhealthy') return 'critical';
  if (row.health === 'starting') return 'info';
  return 'success';
}

export function containerLabel(row: ContainerRow): string {
  if (row.status !== 'running') return row.status.charAt(0).toUpperCase() + row.status.slice(1);
  if (row.health === 'unhealthy') return 'Unhealthy';
  if (row.health === 'starting') return 'Starting';
  if (row.health === 'healthy') return 'Healthy';
  return 'Running';
}

/** Containers grouped by compose project, ungrouped ones last under "Other". */
export function groupContainers(rows: ContainerRow[]): { project: string; rows: ContainerRow[] }[] {
  const groups = new Map<string, ContainerRow[]>();
  for (const row of rows) {
    const key = row.project ?? 'Other';
    groups.set(key, [...(groups.get(key) ?? []), row]);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => (a === 'Other' ? 1 : b === 'Other' ? -1 : a.localeCompare(b)))
    .map(([project, grouped]) => ({ project, rows: grouped }));
}

/** What the host looks like, in one tone and line. */
export function hostState(setup: Setup, snapshot: Snapshot | null): { tone: Tone; label: string } {
  if (!setup.enabled) return { tone: 'neutral', label: 'Off' };
  if (!setup.configured) return { tone: 'warning', label: 'Not set up' };
  if (!snapshot) return { tone: 'info', label: 'Checking' };
  if (!snapshot.health.reachable) return { tone: 'critical', label: 'Offline' };
  return { tone: 'success', label: 'Online' };
}

export function durationText(ms: number | null): string | null {
  if (ms === null) return null;
  if (ms < 1000) return `${ms} ms`;
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} min ${seconds % 60} s`;
}

/** One line about the last reap. */
export function reapLine(summary: ReapSummary): string {
  if (!summary.reachable) return 'The runner was offline, so nothing else ran.';
  const parts = [
    summary.idle_stopped.length ? `${summary.idle_stopped.length} stopped while idle` : null,
    summary.torn_down.length ? `${summary.torn_down.length} torn down` : null,
    summary.orphans.length ? `${summary.orphans.length} orphans removed` : null,
    summary.images_removed.length ? `${summary.images_removed.length} images removed` : null,
    summary.housekeeping_deferred ? 'Cleanup put off while a build runs' : null,
  ].filter(Boolean);
  return parts.length ? `${parts.join(', ')}.` : 'Nothing to clean up.';
}

/** Who asked for a run, in the owner's words: `campaign:12` reads as mission C-12. */
export function purposeLabel(purpose: string): string {
  const mission = /^campaign:(\d+)$/.exec(purpose);
  return mission ? `Mission C-${mission[1]}` : purpose;
}
