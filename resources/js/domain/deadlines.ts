import type { DotTone } from '@anaya/ui';

export interface Deadline {
  id: number;
  summary: string;
  location: string | null;
  course: string | null;
  dueAt: string;
  allDay: boolean;
  /** Reminders are on: the owner's choice, or the phrases in Settings when there is none. */
  tracked: boolean;
  /** The phrases in Settings picked it out. */
  matched: boolean;
  override: 'armed' | 'muted' | null;
}

export interface Deadlines {
  feeds: number;
  upcoming: Deadline[];
  past: Deadline[];
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Time left in the two largest units: "3d 4h", "5h 12m", "12m", "under 1m". */
export function countdown(iso: string, now: Date): string {
  const left = new Date(iso).getTime() - now.getTime();
  if (left <= 0) return 'passed';
  if (left < MINUTE) return 'under 1m';
  const days = Math.floor(left / DAY);
  const hours = Math.floor((left % DAY) / HOUR);
  const minutes = Math.floor((left % HOUR) / MINUTE);
  if (days > 0) return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  if (hours > 0) return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
  return `${minutes}m`;
}

/** Under 2 hours is critical, under a day a warning, anything later calm. */
export function urgencyTone(iso: string, now: Date): DotTone {
  const left = new Date(iso).getTime() - now.getTime();
  if (left < 2 * HOUR) return 'critical';
  if (left < DAY) return 'warning';
  return 'neutral';
}

/** Splits the upcoming list into what gets reminders and what doesn't, each soonest first. */
export function splitUpcoming(upcoming: Deadline[]): { tracked: Deadline[]; untracked: Deadline[] } {
  return {
    tracked: upcoming.filter((deadline) => deadline.tracked),
    untracked: upcoming.filter((deadline) => !deadline.tracked),
  };
}
