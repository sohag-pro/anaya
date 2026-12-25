// Task states and how the Tasks screen groups them. The server owns the rules; this only reads them.
import type { Tone } from '@anaya/ui';
import { CalendarDateTime, fromDate, toCalendarDate, toZoned, type CalendarDate } from '@internationalized/date';
import { daysBetween } from '../lib/format.ts';

export type TaskStatus = 'proposed' | 'needs_clarification' | 'todo' | 'doing' | 'snoozed' | 'done' | 'discarded';
export type Priority = 'p0' | 'p1' | 'p2' | 'p3';

export interface Task {
  id: number;
  title: string;
  notes: string | null;
  dueAt: string | null;
  priority: Priority;
  status: TaskStatus;
  source: 'manual' | 'note' | 'chat' | 'person' | 'email';
  completedAt: string | null;
  createdAt: string;
  /** The model's question while the task needs clarification. */
  question?: string | null;
  confidence?: number | null;
  sourceId?: number | null;
}

export const priorities: { id: Priority; label: string }[] = [
  { id: 'p0', label: 'Urgent' },
  { id: 'p1', label: 'High' },
  { id: 'p2', label: 'Normal' },
  { id: 'p3', label: 'Low' },
];

export const priorityLabel = (priority: Priority) => priorities.find((item) => item.id === priority)!.label;

/** Urgent and High stand out; Normal and Low stay quiet. */
export const priorityTone = (priority: Priority): Tone | null =>
  priority === 'p0' ? 'critical' : priority === 'p1' ? 'warning' : null;

export const statusLabel: Record<TaskStatus, string> = {
  proposed: 'Proposed',
  needs_clarification: 'Has a question',
  todo: 'To do',
  doing: 'In progress',
  snoozed: 'Snoozed',
  done: 'Done',
  discarded: 'Discarded',
};

export type Bucket = 'overdue' | 'today' | 'tomorrow' | 'week' | 'later' | 'none';

export const bucketTitles: Record<Bucket, string> = {
  overdue: 'Overdue',
  today: 'Today',
  tomorrow: 'Tomorrow',
  week: 'Next 7 days',
  later: 'Later',
  none: 'No date',
};

const order: Bucket[] = ['overdue', 'today', 'tomorrow', 'week', 'later', 'none'];

export function bucketOf(task: Task, now: Date, timeZone: string): Bucket {
  if (!task.dueAt) return 'none';
  const due = new Date(task.dueAt);
  if (due.getTime() < now.getTime()) return 'overdue';
  const days = daysBetween(now, due, timeZone);
  if (days === 0) return 'today';
  if (days === 1) return 'tomorrow';
  if (days < 7) return 'week';
  return 'later';
}

/** The active list in sections, keeping the server's order inside each. Empty sections are left out. */
export function groupActive(tasks: Task[], now: Date, timeZone: string): { bucket: Bucket; tasks: Task[] }[] {
  const groups = new Map<Bucket, Task[]>();
  for (const task of tasks) {
    const bucket = bucketOf(task, now, timeZone);
    groups.set(bucket, [...(groups.get(bucket) ?? []), task]);
  }
  return order.filter((bucket) => groups.has(bucket)).map((bucket) => ({ bucket, tasks: groups.get(bucket)! }));
}

export type DuePreset = 'none' | 'evening' | 'tomorrow' | 'next_week';

export const duePresets: { id: DuePreset; label: string }[] = [
  { id: 'none', label: 'No due date' },
  { id: 'evening', label: 'This evening' },
  { id: 'tomorrow', label: 'Tomorrow at 9:00' },
  { id: 'next_week', label: 'Next Monday at 9:00' },
];

const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

/** The instant a preset stands for, as ISO text, worked out on the calendar in the owner's timezone. */
export function presetDue(preset: DuePreset, timeZone: string, at: Date = new Date()): string | null {
  if (preset === 'none') return null;
  const local = fromDate(at, timeZone);
  const today = toCalendarDate(local);
  const atHour = (date: CalendarDate, hour: number) =>
    toZoned(new CalendarDateTime(date.year, date.month, date.day, hour), timeZone)
      .toDate()
      .toISOString();

  if (preset === 'evening') {
    // 18:00 today, or three hours from now once the evening has started.
    if (local.hour < 17) return atHour(today, 18);
    return local.add({ hours: 3 }).set({ minute: 0, second: 0, millisecond: 0 }).toDate().toISOString();
  }
  if (preset === 'tomorrow') return atHour(today.add({ days: 1 }), 9);
  const weekday = weekdays.indexOf(new Intl.DateTimeFormat('en-US', { timeZone, weekday: 'short' }).format(at));
  return atHour(today.add({ days: 7 - weekday }), 9);
}
