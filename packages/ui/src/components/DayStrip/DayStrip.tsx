export const dayStripTones = ['success', 'warning', 'critical', 'none'] as const;
export type DayStripTone = (typeof dayStripTones)[number];

export interface DayStripDay {
  /** The day as `YYYY-MM-DD`. */
  date: string;
  /** `none` means no data yet, such as the days before history began. */
  tone: DayStripTone;
  /** Everything about the day, already formatted, such as "Mon 12 Jan: 99.95% up, 1 outage". */
  label: string;
}

export interface DayStripProps {
  /** Oldest first, so today is on the right. */
  days: readonly DayStripDay[];
  /** Names the strip for assistive technology, such as "Uptime, last 90 days". */
  label: string;
  /** A caption under the left end, such as "90 days ago". */
  startLabel?: string;
  /** A caption under the right end, such as "Today". */
  endLabel?: string;
}

/**
 * A row of thin bars, one per day, for a service's daily status. It is a labelled list, so screen readers
 * announce how many days it holds and can step through them; each day reads its own label. The bars take
 * no focus: they are not controls, and the label of each is also its pointer tooltip.
 */
export function DayStrip({ days, label, startLabel, endLabel }: DayStripProps) {
  return (
    <div className="a-day-strip">
      <ol className="a-day-strip-days" role="list" aria-label={label}>
        {days.map((day) => (
          <li key={day.date} className="a-day-strip-day" data-tone={day.tone} title={day.label}>
            <span className="a-day-strip-text">{day.label}</span>
          </li>
        ))}
      </ol>
      {startLabel || endLabel ? (
        // The days already say when they are, so the captions are for sighted readers only.
        <div className="a-day-strip-captions" aria-hidden="true">
          <span>{startLabel}</span>
          <span>{endLabel}</span>
        </div>
      ) : null}
    </div>
  );
}

DayStrip.options = {};
