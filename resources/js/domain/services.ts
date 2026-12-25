import type { ServiceState } from './tones.ts';

export interface Monitor {
  id: number;
  name: string;
  state: ServiceState;
  status: string | null;
  target: string | null;
  domain: string;
  interval: string | null;
  downSince: string | null;
  statusSince: string | null;
  uptime24h: number | null;
}

export interface StatusEvent {
  id: number;
  monitor: string | null;
  status: string;
  operational: boolean;
  offline: boolean;
  cause: string | null;
  startedAt: string;
  endedAt: string | null;
  reported: boolean;
}

export interface UptimeDay {
  date: string;
  pct: number | null;
  outages: number;
  downSeconds: number;
  offline: boolean;
}

export interface MonitorDetail {
  monitor: Monitor;
  kind: string | null;
  link: string;
  windows: { label: string; pct: number | null; outages: number; downSeconds: number }[];
  days: UptimeDay[];
  events: StatusEvent[];
}

const rank: Record<ServiceState, number> = { offline: 0, degraded: 1, online: 2, paused: 3 };

export const needsAttention = (monitor: Monitor) => monitor.state === 'offline' || monitor.state === 'degraded';

/** Case-insensitive match on the name or the address. */
export function matches(monitor: Monitor, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return monitor.name.toLowerCase().includes(needle) || (monitor.target ?? '').toLowerCase().includes(needle);
}

/** Monitors by root domain, worst domain first, then the bigger one, then by name. */
export function groupByDomain(monitors: Monitor[]): { domain: string; monitors: Monitor[] }[] {
  const groups = new Map<string, Monitor[]>();
  for (const monitor of monitors) groups.set(monitor.domain, [...(groups.get(monitor.domain) ?? []), monitor]);
  const score = (members: Monitor[]) =>
    members.filter((m) => m.state === 'offline').length * 100 + members.filter((m) => m.state === 'degraded').length;
  return [...groups.entries()]
    .map(([domain, members]) => ({
      domain,
      monitors: [...members].sort((a, b) => rank[a.state] - rank[b.state] || a.name.localeCompare(b.name)),
    }))
    .sort(
      (a, b) =>
        score(b.monitors) - score(a.monitors) ||
        b.monitors.length - a.monitors.length ||
        a.domain.localeCompare(b.domain),
    );
}

/** A day's tone on the strip: green at 99.9% and up, red when it went offline or fell below 95%. */
export function dayTone(day: UptimeDay): 'success' | 'warning' | 'critical' | 'none' {
  if (day.pct === null) return 'none';
  if (day.offline || day.pct < 95) return 'critical';
  if (day.pct < 99.9) return 'warning';
  return 'success';
}
