import type { DotTone } from '@anaya/ui';
import { formatDuration, formatPercent } from '../lib/format.ts';

export type PowerStateKind = 'outage' | 'offline' | 'online' | 'waiting';

export interface PowerState {
  kind: PowerStateKind;
  since?: string | null;
}

export interface Point {
  t: string;
  v: number | null;
}

export interface Readout {
  now: number | null;
  lo: number | null;
  hi: number | null;
  series: Point[];
}

export interface Hour {
  at: string;
  avgW: number | null;
  wh: number;
  outage: boolean;
}

export interface Uptime {
  label: string;
  pct: number | null;
  outages: number;
  downSeconds: number;
  trackedSeconds: number | null;
}

export interface VoltageEvent {
  id: number;
  kind: 'low' | 'high';
  startedAt: string;
  endedAt: string | null;
  extremeVoltage: number;
  durationSeconds: number | null;
}

export interface Endurance {
  averageSeconds: number;
  latestSeconds: number;
  samples: number;
  trend: 'steady' | 'shorter' | 'longer';
}

export interface GridOutage {
  id: number;
  startedAt: string;
  endedAt: string | null;
  durationSeconds: number | null;
  stableBeforeSeconds: number | null;
  ipsRuntimeSeconds: number | null;
  darkSeconds: number | null;
}

export interface PowerData {
  state: PowerState;
  lastReadingAt: string | null;
  readouts: { voltage: Readout; power: Readout; current: Readout };
  band: { low: number; high: number };
  ranges: { from: string; to: string }[];
  hours: Hour[];
  energy: { kwh: number; peakW: number | null };
  uptime: Uptime[];
  voltageEvents: VoltageEvent[];
  endurance: Endurance | null;
  outages: GridOutage[];
}

export const stateTone: Record<PowerStateKind, DotTone> = {
  outage: 'critical',
  offline: 'warning',
  online: 'success',
  waiting: 'neutral',
};

export const stateTitle: Record<PowerStateKind, string> = {
  outage: 'Power is out',
  offline: 'No readings',
  online: 'Power is on',
  waiting: 'Waiting for readings',
};

export function seconds(from: string, now: Date): number {
  return Math.max(0, (now.getTime() - new Date(from).getTime()) / 1000);
}

/** The line under the state: how long it has held. */
export function stateDetail(state: PowerState, now: Date): string {
  const held = state.since ? formatDuration(seconds(state.since, now)) : null;
  switch (state.kind) {
    case 'outage':
      return held ? `Out for ${held}. The battery is carrying the house.` : 'The battery is carrying the house.';
    case 'offline':
      return held
        ? `The plug sidecar has been quiet for ${held}. That isn\u2019t necessarily an outage.`
        : 'The plug sidecar has gone quiet. That isn\u2019t necessarily an outage.';
    case 'online':
      return held ? `Steady for ${held}.` : 'Steady.';
    case 'waiting':
      return 'The plug sidecar hasn\u2019t sent anything yet.';
  }
}

/** Tone for a voltage reading against the healthy band. */
export function voltageTone(volts: number | null, band: { low: number; high: number }): DotTone {
  if (volts === null) return 'neutral';
  if (volts < band.low || volts > band.high) return 'critical';
  return 'success';
}

export function formatVolts(volts: number | null): string {
  return volts === null ? 'No reading' : `${Math.round(volts)} V`;
}

export function formatWatts(watts: number | null): string {
  if (watts === null) return 'No reading';
  return watts >= 1000 ? `${(watts / 1000).toFixed(2)} kW` : `${Math.round(watts)} W`;
}

export function formatAmps(milliamps: number | null): string {
  return milliamps === null ? 'No reading' : `${(milliamps / 1000).toFixed(2)} A`;
}

/** "99.98% up", or how long tracking has run when it began inside the window. */
export function uptimeDetail(uptime: Uptime): string {
  if (uptime.pct === null) return 'No readings yet';
  const outages = uptime.outages === 1 ? '1 outage' : `${uptime.outages} outages`;
  const parts = [uptime.outages ? `${outages}, ${formatDuration(uptime.downSeconds)} out` : 'No outages'];
  if (uptime.trackedSeconds !== null) parts.push(`tracked ${formatDuration(uptime.trackedSeconds)}`);
  return parts.join(' · ');
}

export function uptimeValue(uptime: Uptime): string {
  return uptime.pct === null ? '–' : formatPercent(uptime.pct, 3);
}

export function uptimeTone(uptime: Uptime): DotTone {
  if (uptime.pct === null) return 'neutral';
  // Mains drops out more often than a server should; these flag a bad stretch, not every blip.
  if (uptime.pct < 97) return 'critical';
  if (uptime.pct < 99) return 'warning';
  return 'success';
}

export function eventTitle(event: VoltageEvent): string {
  return `${event.kind === 'high' ? 'High' : 'Low'} voltage, ${Math.round(event.extremeVoltage)} V`;
}

export function enduranceLine(endurance: Endurance): string {
  const runs = endurance.samples === 1 ? '1 drained outage' : `${endurance.samples} drained outages`;
  const trend =
    endurance.trend === 'shorter'
      ? ' Recent runs are shorter: the battery may be wearing out.'
      : endurance.trend === 'longer'
        ? ' Recent runs are longer.'
        : '';
  return `Last run ${formatDuration(endurance.latestSeconds)}, from ${runs}.${trend}`;
}

/** What happened during an outage, beyond its length. */
export function outageDetail(outage: GridOutage): string | null {
  const parts: string[] = [];
  if (outage.ipsRuntimeSeconds !== null) parts.push(`battery held ${formatDuration(outage.ipsRuntimeSeconds)}`);
  if (outage.darkSeconds !== null) parts.push(`dark for ${formatDuration(outage.darkSeconds)}`);
  if (outage.stableBeforeSeconds !== null) parts.push(`after ${formatDuration(outage.stableBeforeSeconds)} on`);
  return parts.length ? parts.join(' · ') : null;
}
