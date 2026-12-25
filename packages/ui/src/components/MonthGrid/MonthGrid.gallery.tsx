import { CalendarDate } from '@internationalized/date';
import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { MonthGrid, type MonthGridMark } from './MonthGrid';

/** A fixed today, so the gallery and its screenshot never change with the clock. */
export const sampleToday = new CalendarDate(2026, 12, 25);

/** A fictional December: deadlines, tasks and events, with one day busier than its three dots. */
export const sampleMarks: Record<string, MonthGridMark> = {
  '2026-12-02': { tones: ['info'], label: '1 event' },
  '2026-12-04': { tones: ['critical'], label: '1 deadline' },
  '2026-12-09': { tones: ['neutral', 'info'], label: '1 task, 1 event' },
  '2026-12-14': { tones: ['warning'], label: '1 task due soon' },
  '2026-12-18': { tones: ['critical', 'critical', 'neutral', 'info'], label: '2 deadlines, 1 task, 1 event' },
  '2026-12-25': { tones: ['success'], label: '1 event' },
  '2026-12-29': { tones: ['neutral', 'warning'], label: '2 tasks' },
  // Outside the month on screen, so it draws nothing
  '2027-01-01': { tones: ['info'], label: '1 event' },
};

function Controlled() {
  const [value, setValue] = useState<CalendarDate | null>(new CalendarDate(2026, 12, 18));
  const [focused, setFocused] = useState(new CalendarDate(2026, 12, 18));
  return (
    <Card>
      <MonthGrid
        label="Calendar"
        value={value}
        onChange={setValue}
        focusedDate={focused}
        onFocusChange={setFocused}
        marks={sampleMarks}
        today={sampleToday}
      />
    </Card>
  );
}

export default [
  defineGallery({
    name: 'MonthGrid',
    options: MonthGrid.options,
    render: () => <Controlled />,
    extras: [
      {
        label: 'Nothing selected, on today',
        render: () => (
          <Card>
            <MonthGrid label="Calendar" marks={sampleMarks} today={sampleToday} />
          </Card>
        ),
      },
    ],
  }),
];
