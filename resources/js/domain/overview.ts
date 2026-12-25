import type { DotTone } from '@anaya/ui';

/** One card in "Needs you". `module` names the registry entry whose icon and hue it wears. */
export interface Need {
  id: string;
  module: string;
  title: string;
  detail: string;
  href: string;
  action: string;
}

export type GlanceState = 'ok' | 'warning' | 'critical' | 'off';

/** One home system on the Overview. */
export interface Glance {
  id: string;
  state: GlanceState;
  value: string;
  detail: string;
}

export const glanceTone: Record<GlanceState, DotTone> = {
  ok: 'success',
  warning: 'warning',
  critical: 'critical',
  off: 'neutral',
};

/** The hour of `now` on the owner's clock. */
export function localHour(now: Date, timeZone: string): number {
  const hour = new Intl.DateTimeFormat('en-GB', { hour: 'numeric', hourCycle: 'h23', timeZone }).format(now);
  return Number(hour);
}

/** "Good morning" from 5 to 11, "Good afternoon" to 16, else "Good evening". */
export function greeting(hour: number): string {
  if (hour >= 5 && hour < 12) return 'Good morning';
  if (hour >= 12 && hour < 17) return 'Good afternoon';
  return 'Good evening';
}

/** The first word of the owner's name, for the greeting. */
export function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? '';
}

/** The subtitle under the greeting: the date, then how much waits. */
export function overviewSubtitle(date: string, needs: number): string {
  if (needs === 0) return `${date} · Nothing needs you`;
  return `${date} · ${needs === 1 ? '1 thing needs you' : `${needs} things need you`}`;
}
