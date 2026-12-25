// Claude: how the billing route, a plan-limit window and its forecast read.

import type { Tone } from '@anaya/ui';
import { formatDuration, formatPercent } from '../lib/format.ts';

export type BillingMode = 'off' | 'api' | 'fallback';

export const billingLabel: Record<BillingMode, string> = {
  off: 'Subscription',
  api: 'API key',
  fallback: 'Subscription while the API credit is out',
};

export const billingDetail: Record<BillingMode, string> = {
  off: 'No API key is set, so every call uses the subscription.',
  api: 'Calls use the Console API key and fall back to the subscription if it fails.',
  fallback: 'Anaya tries the API key again now and then and moves back once it works.',
};

export type Forecast =
  | { state: 'maxed' }
  | { state: 'hit'; eta: string; ratePerHour: number }
  | { state: 'safe'; atReset: number; ratePerHour: number }
  | { state: 'unknown' };

export interface LimitWindow {
  id: string;
  label: string;
  kind: 'session' | 'weekly' | 'spend';
  used: number;
  resetsAt: string | null;
  forecast: Forecast;
}

export interface Levels {
  session: number;
  weekly: number;
}

/** The level at which background work waits for this window, if any. */
export function levelFor(window: LimitWindow, levels: Levels): number | null {
  if (window.kind === 'session') return levels.session;
  if (window.kind === 'weekly') return levels.weekly;
  return null;
}

/** Green below the level, orange from it, red once used up. */
export function windowTone(window: LimitWindow, levels: Levels): Tone {
  if (window.used >= 100) return 'critical';
  const level = levelFor(window, levels);
  if (level !== null && window.used >= level) return 'warning';
  return 'success';
}

/** "Resets in 2 h 5 min", or nothing without a future reset. */
export function resetText(resetsAt: string | null, now: Date = new Date()): string | null {
  if (!resetsAt) return null;
  const seconds = (new Date(resetsAt).getTime() - now.getTime()) / 1000;
  if (seconds <= 0) return 'Resetting now';
  return `Resets in ${formatDuration(seconds)}`;
}

/** Where the window is heading, in a sentence. */
export function forecastText(forecast: Forecast, now: Date = new Date()): string | null {
  switch (forecast.state) {
    case 'maxed':
      return 'Used up until it resets.';
    case 'hit': {
      const seconds = (new Date(forecast.eta).getTime() - now.getTime()) / 1000;
      return `At this pace it runs out in ${formatDuration(seconds)}.`;
    }
    case 'safe':
      return `At this pace it ends near ${formatPercent(forecast.atReset, 0)}.`;
    default:
      return null;
  }
}

/** "$0.42", in US dollars with cents, as Claude bills. */
export function formatUsd(value: number): string {
  return `$${value.toFixed(value > 0 && value < 0.01 ? 4 : 2)}`;
}

/** "92%", or a dash before any call today. */
export function successText(rate: number | null): string {
  return rate === null ? '-' : formatPercent(rate * 100, 0);
}

/** How long a hit kept the window locked: "45 min", "Still locked". */
export function lockedText(minutes: number, recovered: boolean): string {
  return recovered ? formatDuration(minutes * 60) : 'Still locked';
}

export type ProbeReason = 'not_configured' | 'probe_failed' | 'unavailable' | 'logged_out';

/** Why the newest reading failed, for the banner over stale windows. */
export const probeReason: Record<ProbeReason, string> = {
  not_configured: 'The plan-limits probe is not set up. Set CLAUDE_LIMITS_CONFIG_DIR on the server.',
  probe_failed: 'The plan-limits probe failed.',
  unavailable: 'Claude returned no plan limits.',
  logged_out: 'The plan-limits login is signed out.',
};

/** The level choices for the guard. */
export const levelChoices = [70, 75, 80, 85, 90, 95, 100];
