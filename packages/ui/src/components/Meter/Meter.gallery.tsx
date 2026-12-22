import { defineGallery } from '../../gallery';
import { Meter } from './Meter';

export default [
  defineGallery({
    name: 'Meter',
    options: Meter.options,
    render: () => (
      <Meter
        label="Budget by category"
        segments={[
          { label: 'Food', value: 6120, hue: 'orange' },
          { label: 'Transport', value: 3980, hue: 'blue' },
          { label: 'Bills', value: 3450, hue: 'purple' },
          { label: 'Other', value: 4690, hue: 'gray' },
        ]}
      />
    ),
  }),
];
