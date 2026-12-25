import type { DotTone } from '@anaya/ui';

export interface Scan {
  function: string | null;
  state: string | null;
  percent: number | null;
  errors: number;
  endedAt: number | null;
}

export interface Pool {
  name: string;
  status: string;
  healthy: boolean;
  size: number;
  used: number;
  free: number;
  scan: Scan | null;
}

export interface Disk {
  name: string;
  brand: string | null;
  model: string;
  size: number;
  type: string | null;
  temperature: number | null;
  pool: string | null;
}

export interface Alert {
  level: string;
  text: string;
  at: number | null;
}

export interface Container {
  id: string;
  name: string;
  image: string;
  state: string;
  ports: string[];
}

export interface App {
  name: string;
  state: string;
  version: string | null;
  update: boolean;
  custom: boolean;
  portal: string | null;
  containers: Container[];
}

export interface Instance {
  name: string;
  kind: string;
  status: string;
  autostart: boolean;
  os: string | null;
  cpuLimit: number;
  memoryLimit: number | null;
  lan: string | null;
  tailnet: string | null;
  live: { cpuPercent: number; memoryUsed: number; processes: number; rx: number | null; tx: number | null } | null;
}

export interface Snapshot {
  system: {
    hostname: string;
    version: string | null;
    model: string | null;
    product: string | null;
    cores: number | null;
    memory: number;
    uptimeSeconds: number;
    load: number[];
  };
  cpu: { now: number | null; mean: number | null; points: number[] };
  temperature: { now: number | null; points: number[] };
  memory: { total: number; used: number | null; arc: number | null; points: number[] };
  network: { interface: string | null; rx: number | null; tx: number | null };
  pools: Pool[];
  disks: Disk[];
  alerts: Alert[];
  docker: { status: string; description: string | null };
  apps: App[];
  instances: Instance[];
  probe: boolean;
}

/** Warning and critical thresholds, from the first version's panel. */
export const limits = {
  cpu: [70, 90],
  memory: [80, 92],
  temperature: [70, 85],
  disk: [45, 55],
  pool: [80, 90],
} as const;

export function levelTone(value: number | null | undefined, [warn, bad]: readonly [number, number]): DotTone {
  if (value === null || value === undefined) return 'neutral';
  if (value >= bad) return 'critical';
  if (value >= warn) return 'warning';
  return 'success';
}

export function memoryPercent(memory: Snapshot['memory']): number | null {
  if (memory.used === null || memory.total <= 0) return null;
  return (100 * memory.used) / memory.total;
}

export function poolPercent(pool: Pool): number {
  return pool.size > 0 ? (100 * pool.used) / pool.size : 0;
}

export function poolTone(pool: Pool): DotTone {
  if (!pool.healthy || pool.status !== 'ONLINE') return 'critical';
  return levelTone(poolPercent(pool), limits.pool);
}

const alertTones: Record<string, DotTone> = {
  EMERGENCY: 'critical',
  CRITICAL: 'critical',
  ALERT: 'critical',
  ERROR: 'critical',
  WARNING: 'warning',
  NOTICE: 'info',
  INFO: 'info',
};

export function alertTone(level: string): DotTone {
  return alertTones[level] ?? 'neutral';
}

/** Alerts that need someone: critical, alert, error or emergency. */
export function seriousAlerts(alerts: Alert[]): number {
  return alerts.filter((alert) => alertTone(alert.level) === 'critical').length;
}

export function appTone(state: string): DotTone {
  if (state === 'RUNNING') return 'success';
  if (state === 'STOPPED') return 'neutral';
  if (state === 'DEPLOYING') return 'info';
  return 'warning';
}

/** "Running", "Stopped": TrueNAS states in sentence case. */
export function stateLabel(state: string): string {
  const lower = state.replaceAll('_', ' ').toLowerCase();
  return lower.charAt(0).toUpperCase() + lower.slice(1);
}

const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/** Sizes in decimal units, the ones printed on drive labels: "4 TB", "512 GB", "1.2 TB". */
export function formatBytes(bytes: number): string {
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const places = value < 10 && unit > 0 ? 1 : 0;
  return `${Number(value.toFixed(places))} ${units[unit]}`;
}

/** TrueNAS reports interface traffic in kilobits a second: "340 kb/s", "1.2 Mb/s". */
export function formatKilobits(kilobits: number): string {
  if (kilobits >= 1000) return `${Number((kilobits / 1000).toFixed(1))} Mb/s`;
  return `${Math.round(kilobits)} kb/s`;
}

/** Bytes a second from the container probe, as a bit rate. */
export function formatByteRate(bytes: number): string {
  return formatKilobits((bytes * 8) / 1000);
}

/** "12.4%" under ten, "42%" above. */
export function formatLoad(percent: number): string {
  return `${Number(percent.toFixed(percent < 10 ? 1 : 0))}%`;
}
