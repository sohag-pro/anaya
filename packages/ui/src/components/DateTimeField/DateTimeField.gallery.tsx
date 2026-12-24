import { CalendarDate, CalendarDateTime, getLocalTimeZone, today } from '@internationalized/date';
import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { ShellReactContext, type ShellContext } from '../AppShell/shell-context';
import { DateTimeField } from './DateTimeField';
import { DateTimeFieldPreviewBox } from './DateTimeFieldPreviewBox';

const none = () => undefined;

// A fixed date, so the default baseline never changes with the calendar.
const sample = {
  minute: new CalendarDateTime(2026, 3, 14, 9, 30),
  day: new CalendarDate(2026, 3, 14),
} as const;

/**
 * An open calendar in a box of its own. It shows this month, so today has its mark, and a selected day a week away
 * from today in the same month. Days before the 3rd are out of range.
 */
function OpenCalendar() {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const now = today(getLocalTimeZone());
  const picked = now.day < 15 ? now.add({ days: 7 }) : now.subtract({ days: 7 });
  const shell: ShellContext = {
    densityComputed: 'regular',
    overlayModal: null,
    overlayPopover: host,
    scrollRoot: null,
    live: none,
  };
  return (
    <ShellReactContext.Provider value={shell}>
      <DateTimeFieldPreviewBox boxRef={setHost}>
        {host ? (
          <DateTimeField
            label="Due"
            defaultOpen
            defaultValue={new CalendarDateTime(picked.year, picked.month, picked.day, 17, 0)}
            minValue={new CalendarDateTime(now.year, now.month, 3)}
          />
        ) : null}
      </DateTimeFieldPreviewBox>
    </ShellReactContext.Provider>
  );
}

export default [
  defineGallery({
    name: 'DateTimeField',
    options: DateTimeField.options,
    render: ({ granularity }) => (
      <DateTimeField label={granularity === 'day' ? 'Due date' : 'Remind me at'} granularity={granularity} defaultValue={sample[granularity]} />
    ),
    extras: [
      {
        label: 'Empty, with a description',
        render: () => <DateTimeField label="Starts" description="In your time zone." />,
      },
      {
        label: 'Invalid',
        render: () => <DateTimeField label="Remind me at" defaultValue={sample.minute} errorMessage="Pick a time in the future." />,
      },
      {
        label: 'Disabled',
        render: () => <DateTimeField label="Remind me at" defaultValue={sample.minute} isDisabled />,
      },
      {
        label: 'Open calendar',
        render: () => <OpenCalendar />,
      },
    ],
  }),
];
