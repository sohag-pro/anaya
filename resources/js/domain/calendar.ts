// Calendar: feed events, tracked deadlines and dated tasks on one month.

import type { IconName, SymbolHue, Tone } from '@anaya/ui';

export type ItemKind = 'event' | 'deadline' | 'task';

export interface CalendarItem {
  key: string;
  kind: ItemKind;
  id: number;
  title: string;
  /** ISO timestamp: a deadline's due moment, an event's start, a task's due time. */
  at: string;
  /** The local day, `YYYY-MM-DD`. */
  day: string;
  endsAt: string | null;
  allDay: boolean;
  location: string | null;
  source: string | null;
  done: boolean;
}

export const kindLabel: Record<ItemKind, string> = { event: 'Event', deadline: 'Deadline', task: 'Task' };
export const kindTone: Record<ItemKind, Tone> = { event: 'info', deadline: 'critical', task: 'warning' };
export const kindIcon: Record<ItemKind, IconName> = { event: 'calendar', deadline: 'clock', task: 'tasks' };
export const kindHue: Record<ItemKind, SymbolHue> = { event: 'indigo', deadline: 'red', task: 'orange' };

/** Items per local day, in time order. */
export function byDay(items: readonly CalendarItem[]): Map<string, CalendarItem[]> {
  const days = new Map<string, CalendarItem[]>();
  for (const item of items) {
    const list = days.get(item.day) ?? [];
    list.push(item);
    days.set(item.day, list);
  }
  return days;
}

function plural(count: number, word: string): string {
  return `${count} ${word}${count === 1 ? '' : 's'}`;
}

/** What a day holds, for the dots under its number and for screen readers. */
export function dayMark(items: readonly CalendarItem[]): { tones: Tone[]; label: string } {
  const open = items.filter((item) => !item.done);
  const count = (kind: ItemKind) => open.filter((item) => item.kind === kind).length;
  const parts: string[] = [];
  const tones: Tone[] = [];
  for (const [kind, word] of [
    ['deadline', 'deadline'],
    ['task', 'task'],
    ['event', 'event'],
  ] as const) {
    const n = count(kind);
    if (n) {
      parts.push(plural(n, word));
      tones.push(kindTone[kind]);
    }
  }
  return { tones, label: parts.join(', ') };
}

/** "All day", "9:30 AM" or "9:30 to 10:15 AM", in the owner's time zone. */
export function timeLine(item: Pick<CalendarItem, 'at' | 'endsAt' | 'allDay' | 'kind'>, timeZone: string): string {
  if (item.allDay) return 'All day';
  const format = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', timeZone });
  const start = format.format(new Date(item.at));
  if (item.kind === 'deadline') return `Due ${start}`;
  if (item.kind === 'task') return `Due ${start}`;
  if (!item.endsAt) return start;
  return `${start} to ${format.format(new Date(item.endsAt))}`;
}

/** The detail line under an item's title. */
export function detailLine(item: CalendarItem, timeZone: string): string {
  return [timeLine(item, timeZone), item.location, item.source, item.done ? 'Done' : null].filter(Boolean).join(' · ');
}
