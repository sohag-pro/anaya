import { defineGallery } from '../../gallery';
import { NumberField } from './NumberField';

const minutes: Intl.NumberFormatOptions = { style: 'unit', unit: 'minute', unitDisplay: 'long' };

export default [
  defineGallery({
    name: 'NumberField',
    options: NumberField.options,
    render: () => <NumberField label="Remind me before" defaultValue={15} minValue={0} maxValue={120} step={5} formatOptions={minutes} />,
    extras: [
      {
        label: 'With a description',
        render: () => (
          <NumberField label="Keep backups for" description="Older backups are deleted each night." defaultValue={30} minValue={1} maxValue={365} formatOptions={{ style: 'unit', unit: 'day', unitDisplay: 'long' }} />
        ),
      },
      {
        label: 'At the maximum',
        render: () => <NumberField label="Budget used" defaultValue={1} minValue={0} maxValue={1} step={0.05} formatOptions={{ style: 'percent' }} />,
      },
      {
        label: 'Invalid',
        render: () => <NumberField label="Guests" name="guests" defaultValue={0} minValue={0} errorMessage="Invite at least one guest." />,
      },
      {
        label: 'Disabled',
        render: () => <NumberField label="Remind me before" defaultValue={60} formatOptions={minutes} isDisabled />,
      },
    ],
  }),
];
