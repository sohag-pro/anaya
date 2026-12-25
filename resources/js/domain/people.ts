import type { DotTone } from '@anaya/ui';

export type CadenceState = 'on_track' | 'soon' | 'overdue';

export interface Cadence {
  state: CadenceState;
  everyDays: number;
  since: string;
  dueAt: string;
}

export interface NextDate {
  kind: string;
  label: string;
  on: string;
  days: number;
  turns: number | null;
}

export interface PersonRow {
  id: number;
  name: string;
  organization: string | null;
  jobTitle: string | null;
  vip: boolean;
  channel: { kind: string; value: string } | null;
  cadence: Cadence | null;
  lastContactAt: string | null;
  nextDate: NextDate | null;
  groups: number[];
}

export interface Channel {
  id?: number;
  kind: string;
  label: string | null;
  value: string;
  isPrimary: boolean;
  href?: string | null;
}

export interface Address {
  id?: number;
  label: string | null;
  line1: string | null;
  line2: string | null;
  city: string | null;
  region: string | null;
  postalCode: string | null;
  countryCode: string | null;
}

export interface PersonDateValue {
  id?: number;
  kind: string;
  title: string | null;
  month: number;
  day: number;
  year: number | null;
  remind: boolean;
  leadDays: number;
  next?: string | null;
  days?: number | null;
  turns?: number | null;
}

export interface Field {
  id?: number;
  label: string;
  value: string;
}

export interface Details {
  channels: Channel[];
  addresses: Address[];
  dates: PersonDateValue[];
  fields: Field[];
  groups: number[];
}

export interface PersonValue {
  id: number;
  displayName: string;
  firstName: string | null;
  lastName: string | null;
  nickname: string | null;
  organization: string | null;
  jobTitle: string | null;
  bio: string | null;
  relationshipTypeId: number | null;
  contactEveryDays: number | null;
  lastContactAt: string | null;
  vip: boolean;
}

export interface Group {
  id: number;
  name: string;
}

export interface RelationshipKind {
  id: number;
  label: string;
  inverseLabel: string;
  symmetric: boolean;
}

export const cadenceLabel: Record<CadenceState, string> = {
  on_track: 'On track',
  soon: 'Due soon',
  overdue: 'Overdue',
};

export const cadenceTone: Record<CadenceState, DotTone> = {
  on_track: 'success',
  soon: 'warning',
  overdue: 'critical',
};

export const channelLabel: Record<string, string> = {
  email: 'Email',
  phone: 'Phone',
  whatsapp: 'WhatsApp',
  telegram: 'Telegram',
  signal: 'Signal',
  url: 'Website',
  github: 'GitHub',
  linkedin: 'LinkedIn',
  x: 'X',
  other: 'Other',
};

export const dateLabel: Record<string, string> = {
  birthday: 'Birthday',
  anniversary: 'Anniversary',
  memorial: 'Memorial',
  custom: 'Other',
};

const monthDayFormat = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' });
const fullDateFormat = new Intl.DateTimeFormat(undefined, {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});

/** "1 Mar", for a yearly date with no year. */
export function formatMonthDay(month: number, day: number): string {
  return monthDayFormat.format(new Date(Date.UTC(2000, month - 1, day)));
}

function plural(count: number, word: string): string {
  return `${count} ${word}${count === 1 ? '' : 's'}`;
}

export function inDays(days: number): string {
  if (days === 0) return 'today';
  if (days === 1) return 'tomorrow';
  return `in ${days} days`;
}

/** "Every 30 days · overdue by 10 days", "Every 2 weeks · due in 3 days". */
export function cadenceLine(cadence: Cadence, now: Date = new Date()): string {
  const every =
    cadence.everyDays % 7 === 0 && cadence.everyDays >= 14
      ? `Every ${cadence.everyDays / 7} weeks`
      : `Every ${plural(cadence.everyDays, 'day')}`;
  const left = Math.round((new Date(cadence.dueAt).getTime() - now.getTime()) / 86_400_000);
  if (left < 0) return `${every} · overdue by ${plural(-left, 'day')}`;
  return `${every} · due ${inDays(left)}`;
}

/** "Birthday · 1 Mar · in 3 days · turns 37", or with no label and a year "1 Mar 1989 · in 3 days". */
export function dateLine(
  label: string | null,
  month: number,
  day: number,
  days: number | null,
  turns: number | null,
  kind: string,
  year: number | null = null,
): string {
  const when = year ? fullDateFormat.format(new Date(Date.UTC(year, month - 1, day))) : formatMonthDay(month, day);
  const parts = label ? [label, when] : [when];
  if (days !== null && days <= 60) parts.push(inDays(days));
  if (turns !== null && turns > 0) parts.push(kind === 'birthday' ? `turns ${turns}` : plural(turns, 'year'));
  return parts.join(' · ');
}

export function nextDateLine(next: NextDate): string {
  const parts = [next.label, inDays(next.days)];
  if (next.turns !== null && next.turns > 0 && next.kind === 'birthday') parts.push(`turns ${next.turns}`);
  return parts.join(' · ');
}

/** One address on as few lines as it needs. */
export function addressText(address: Address): string {
  const place = [address.city, address.region, address.postalCode].filter(Boolean).join(', ');
  return [address.line1, address.line2, place, address.countryCode].filter(Boolean).join('\n');
}

/** "Product lead at Example Co", "Example Co", or nothing. */
export function roleLine(jobTitle: string | null, organization: string | null): string | null {
  if (jobTitle && organization) return `${jobTitle} at ${organization}`;
  return jobTitle || organization || null;
}
