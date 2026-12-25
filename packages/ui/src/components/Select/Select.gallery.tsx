import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { ShellReactContext, type ShellContext } from '../AppShell/shell-context';
import { MenuPreviewBox } from '../Menu/MenuPreviewBox';
import { Select } from './Select';

const none = () => undefined;

const reminders = [
  { id: '15m', label: '15 minutes' },
  { id: '1h', label: '1 hour' },
  { id: '1d', label: '1 day', description: 'At 9:00 the day before' },
];

/** An open list that portals into a box of its own, so it sits in the gallery cell and not over the page. */
function OpenSelect() {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const shell: ShellContext = { densityComputed: 'regular', overlayModal: null, overlayPopover: host, scrollRoot: null, live: none };
  return (
    <ShellReactContext.Provider value={shell}>
      <MenuPreviewBox boxRef={setHost}>{host ? <SelectOpen /> : null}</MenuPreviewBox>
    </ShellReactContext.Provider>
  );
}

function SelectOpen() {
  return <Select label="Reminder time" items={reminders} defaultSelectedKey="1h" defaultOpen />;
}

export default [
  defineGallery({
    name: 'Select',
    options: Select.options,
    render: () => <Select label="Reminder time" items={reminders} defaultSelectedKey="1h" />,
    extras: [
      { label: 'Open', render: () => <OpenSelect /> },
      {
        label: 'With a placeholder and a description',
        render: () => <Select label="Repeat" placeholder="Choose how often" description="Reminders repeat until you mark the task done." items={reminders} />,
      },
      {
        label: 'Invalid',
        render: () => <Select label="Reminder time" name="reminder" placeholder="Choose a time" items={reminders} errorMessage="Choose when to be reminded." />,
      },
      {
        label: 'Disabled',
        render: () => <Select label="Reminder time" items={reminders} defaultSelectedKey="15m" isDisabled />,
      },
    ],
  }),
];
