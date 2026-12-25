import type { DotTone } from '@anaya/ui';
import { formatDate } from '../lib/format.ts';

export type CarState = 'moving' | 'idling' | 'parked' | 'offline';
export type Standing = 'overdue' | 'soon' | 'fine' | 'unscheduled';

export interface Live {
  source: 'live' | 'banked' | null;
  state: CarState;
  lat?: number | null;
  lng?: number | null;
  speed?: number;
  course?: number;
  ignition?: boolean | null;
  battery?: number | null;
  charging?: boolean | null;
  gsm?: number | null;
  satellites?: number | null;
  odometerKm?: number | null;
  engineLocked?: boolean | null;
  fixAt?: string | null;
  stoppedFor?: string | null;
  tail?: [number, number][];
}

export interface VehicleSummary {
  id: number;
  name: string;
  plate: string | null;
  model: string | null;
  active: boolean;
  lastSyncedAt: string | null;
  live?: Live;
}

export interface Paper {
  id: number;
  kind: string;
  kindLabel: string;
  label: string;
  issuedOn: string | null;
  expiresOn: string;
  days: number;
  standing: Standing;
  remindDays: number[];
  automatic: boolean;
}

export interface Service {
  id: number;
  kind: string;
  kindLabel: string;
  performedOn: string;
  odometerKm: number | null;
  nextDueOn: string | null;
  nextDueKm: number | null;
  days: number | null;
  kmLeft: number | null;
  standing: Standing;
  notes: string | null;
}

export interface Trip {
  day: string;
  distanceKm: number;
  topSpeed: number;
  engineHours: number;
  movingSeconds: number;
  idleSeconds: number;
  stopSeconds: number;
}

export interface CarEvent {
  id: number;
  kind: string;
  label: string;
  at: string;
  speed: number | null;
  zone: string | null;
  detail: string | null;
}

export interface CarDetail {
  vehicle: VehicleSummary;
  live: Live;
  documents: Paper[];
  services: Service[];
  trips: Trip[];
  events: CarEvent[];
  overdue: number;
  today: string;
}

export const stateLabel: Record<CarState, string> = {
  moving: 'Moving',
  idling: 'Idling',
  parked: 'Parked',
  offline: 'Offline',
};

export const stateTone: Record<CarState, DotTone> = {
  moving: 'success',
  idling: 'warning',
  parked: 'info',
  offline: 'neutral',
};

export const standingTone: Record<Standing, DotTone> = {
  overdue: 'critical',
  soon: 'warning',
  fine: 'success',
  unscheduled: 'neutral',
};

/** A calendar date such as "2027-01-01", read at noon so no timezone moves it to another day. */
export function formatDay(day: string): string {
  return formatDate(`${day.slice(0, 10)}T12:00:00`);
}

const number = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const whole = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });

/** "38.1 km", "12,400 km". */
export function formatKm(km: number | null | undefined): string {
  if (km === null || km === undefined) return 'No reading';
  return `${km >= 1000 ? whole.format(km) : number.format(km)} km`;
}

export function formatSpeed(kmh: number | null | undefined): string {
  return kmh === null || kmh === undefined ? 'No reading' : `${whole.format(kmh)} km/h`;
}

/** "Moving at 42 km/h", "Parked for 2h 5min", "Offline". */
export function stateLine(live: Live): string {
  switch (live.state) {
    case 'moving':
      return `Moving at ${formatSpeed(live.speed ?? 0)}`;
    case 'idling':
    case 'parked':
      return live.stoppedFor ? `${stateLabel[live.state]} for ${live.stoppedFor}` : stateLabel[live.state];
    case 'offline':
      return 'Offline';
  }
}

export function daysPhrase(days: number): string {
  if (days === 0) return 'today';
  if (days === 1) return 'tomorrow';
  if (days === -1) return 'yesterday';
  return days > 0 ? `in ${days} days` : `${-days} days ago`;
}

/** "Expires in 12 days", "Expired 3 days ago". */
export function paperLine(paper: Paper): string {
  return paper.days < 0 ? `Expired ${daysPhrase(paper.days)}` : `Expires ${daysPhrase(paper.days)}`;
}

/** "Reminds 30, 15, 7 and 1 days before". */
export function remindLine(days: number[]): string {
  if (days.length === 0) return 'No reminders';
  const sorted = [...days].sort((a, b) => b - a);
  const list =
    sorted.length === 1 ? `${sorted[0]}` : `${sorted.slice(0, -1).join(', ')} and ${sorted[sorted.length - 1]}`;
  if (sorted.length === 1 && sorted[0] === 0) return 'Reminds on the day';
  return `Reminds ${list} ${sorted.length === 1 && sorted[0] === 1 ? 'day' : 'days'} before`;
}

/** "Due in 40 days or 1,200 km", "Overdue by 300 km", "No schedule". */
export function serviceLine(service: Service): string {
  const parts: string[] = [];
  if (service.days !== null) {
    parts.push(
      service.days < 0
        ? `overdue by ${-service.days} ${service.days === -1 ? 'day' : 'days'}`
        : `due ${daysPhrase(service.days)}`,
    );
  }
  if (service.kmLeft !== null) {
    parts.push(service.kmLeft < 0 ? `${formatKm(-service.kmLeft)} over` : `${formatKm(service.kmLeft)} to go`);
  } else if (service.nextDueKm !== null) {
    parts.push(`at ${formatKm(service.nextDueKm)}`);
  }
  if (parts.length === 0) return 'No schedule';
  const line = parts.join(', ');
  return line.charAt(0).toUpperCase() + line.slice(1);
}

/** "Done 1 Jun 2026 at 40,000 km". */
export function serviceDone(service: Service): string {
  const at = service.odometerKm !== null ? ` at ${formatKm(service.odometerKm)}` : '';
  return `Done ${formatDay(service.performedOn)}${at}`;
}

/** Turns "7 30, 15" into the server's reminder list, for a live preview. */
export function parseRemind(text: string): number[] {
  const days = text
    .split(/[\s,;]+/)
    .filter((part) => /^\d+$/.test(part))
    .map(Number)
    .filter((day) => day >= 0 && day <= 365);
  const unique = [...new Set(days)].sort((a, b) => b - a);
  return unique.length ? unique : [30, 15, 7, 1];
}

/** "Speeding at 96 km/h", "Left Home Base". */
export function eventLine(event: CarEvent): string {
  if (event.kind === 'overspeed') return event.speed ? `Speeding at ${formatSpeed(event.speed)}` : 'Speeding';
  if (event.zone) return `${event.label.replace(' a zone', '')} ${event.zone}`;
  return event.detail ?? event.label;
}

export interface WeekTotals {
  distanceKm: number;
  days: number;
  topSpeed: number;
}

/** Driving in the last seven days with a trip. */
export function weekTotals(trips: Trip[], today: string): WeekTotals {
  const end = new Date(`${today}T12:00:00Z`).getTime();
  const recent = trips.filter((trip) => {
    const age = (end - new Date(`${trip.day}T12:00:00Z`).getTime()) / 86_400_000;
    return age >= 0 && age < 7;
  });
  return {
    distanceKm: recent.reduce((sum, trip) => sum + trip.distanceKm, 0),
    days: recent.filter((trip) => trip.distanceKm > 0).length,
    topSpeed: recent.reduce((top, trip) => Math.max(top, trip.topSpeed), 0),
  };
}
