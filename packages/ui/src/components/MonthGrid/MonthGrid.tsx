import { getLocalTimeZone, isSameDay, today as todayIn, type CalendarDate } from '@internationalized/date';
import { useContext, useId } from 'react';
import {
  Calendar,
  CalendarCell,
  CalendarGrid,
  CalendarGridBody,
  CalendarGridHeader,
  CalendarHeaderCell,
  CalendarStateContext,
  Heading,
} from 'react-aria-components';
import type { Tone } from '../../tones';
import { Button } from '../Button/Button';

/** What a day holds, already summed up by the caller. */
export interface MonthGridMark {
  /** One dot per tone, in order. Only the first three are drawn. */
  tones: readonly Tone[];
  /** Read by assistive technology after the date, such as "2 deadlines, 1 task". */
  label: string;
}

/** The most dots a day draws; a busier day still reads every item in its label. */
const maxMarks = 3;

export interface MonthGridProps {
  /** Names the calendar for assistive technology, such as "Calendar". Screen readers add the month. */
  label: string;
  /** The selected day. Pass it with `onChange` to control the selection. */
  value?: CalendarDate | null;
  defaultValue?: CalendarDate | null;
  /** Called with the day the user picks, by pointer, keyboard or the Today button. */
  onChange?(date: CalendarDate): void;
  /**
   * The day that holds keyboard focus. Its month is the month shown, so this controls which month is on screen.
   * Pass it with `onFocusChange` to control the month.
   */
  focusedDate?: CalendarDate;
  defaultFocusedDate?: CalendarDate;
  /** Called whenever focus moves to another day, by the arrows, the keyboard or the Today button. */
  onFocusChange?(date: CalendarDate): void;
  /** Marks keyed by day as `YYYY-MM-DD`. Days outside the shown month draw none. */
  marks?: Readonly<Record<string, MonthGridMark>>;
  /** The day the ring and the Today button use. Defaults to today in the user's time zone; tests and the gallery fix it. */
  today?: CalendarDate;
}

/**
 * A month calendar for the Calendar screen: the month name with a Today button and arrows, the weekday names, then
 * six weeks of days. Each day can show up to three tone dots for what it holds, and reads their label after the
 * date. React Aria's `Calendar` gives the grid its keyboard model (arrows, Page Up and Down, Home and End) and its
 * screen-reader names. Days of the months before and after are shown muted and take no focus. It sits on a card or
 * a sheet, where its ring and marks reach 3:1.
 */
export function MonthGrid({ label, value, defaultValue, onChange, focusedDate, defaultFocusedDate, onFocusChange, marks, today }: MonthGridProps) {
  const current = today ?? todayIn(getLocalTimeZone());
  return (
    <Calendar<CalendarDate>
      className="a-month-grid"
      aria-label={label}
      value={value}
      defaultValue={defaultValue}
      onChange={onChange}
      focusedValue={focusedDate}
      defaultFocusedValue={defaultFocusedDate ?? (focusedDate ? undefined : (value ?? defaultValue ?? current))}
      onFocusChange={onFocusChange}
    >
      <header className="a-month-grid-header">
        <Heading className="a-month-grid-heading" />
        <TodayButton today={current} />
        <Button slot="previous" variant="plain" icon="chevron-left" label="Previous month" />
        <Button slot="next" variant="plain" icon="chevron-right" label="Next month" />
      </header>
      <CalendarGrid className="a-month-grid-grid" weekdayStyle="short">
        <CalendarGridHeader>{(day) => <CalendarHeaderCell className="a-month-grid-weekday">{day}</CalendarHeaderCell>}</CalendarGridHeader>
        <CalendarGridBody>{(date) => <Day date={date} mark={marks?.[date.toString()]} isCurrent={isSameDay(date, current)} />}</CalendarGridBody>
      </CalendarGrid>
    </Calendar>
  );
}

MonthGrid.options = {};

function TodayButton({ today }: { today: CalendarDate }) {
  const state = useContext(CalendarStateContext);
  return (
    <Button
      // Inside a Calendar every button is taken for an arrow unless it opts out of the slots
      slot={null}
      variant="plain"
      onPress={() => {
        state?.setFocusedDate(today);
        state?.selectDate(today);
      }}
    >
      Today
    </Button>
  );
}

function Day({ date, mark, isCurrent }: { date: CalendarDate; mark: MonthGridMark | undefined; isCurrent: boolean }) {
  const labelId = useId();
  return (
    // React Aria sets data-today from the real clock, so the `today` prop has an attribute of its own.
    <CalendarCell date={date} className="a-month-grid-cell" data-current={isCurrent || undefined}>
      {({ formattedDate, isOutsideMonth }) => {
        const shown = isOutsideMonth ? undefined : mark;
        return (
          <>
            <span className="a-month-grid-day">{formattedDate}</span>
            <span className="a-month-grid-marks" aria-hidden="true">
              {shown?.tones.slice(0, maxMarks).map((tone, index) => (
                <span key={index} className="a-month-grid-mark" data-tone={tone} />
              ))}
            </span>
            {shown?.label ? <Description id={labelId} text={shown.label} /> : null}
          </>
        );
      }}
    </CalendarCell>
  );
}

/**
 * The day's mark label, as the description of its cell. React Aria names the cell with an aria-label (the full
 * date) and passes no aria-describedby through, so the label points the cell at itself once it mounts.
 */
function Description({ id, text }: { id: string; text: string }) {
  return (
    <span
      className="a-month-grid-label"
      id={id}
      ref={(el) => {
        const cell = el?.parentElement;
        if (!cell) return;
        cell.setAttribute('aria-describedby', id);
        return () => cell.removeAttribute('aria-describedby');
      }}
    >
      {text}
    </span>
  );
}
