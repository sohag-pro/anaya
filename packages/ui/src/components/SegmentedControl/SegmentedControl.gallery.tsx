import { defineGallery } from '../../gallery';
import { SegmentedControl } from './SegmentedControl';

const ranges = [
  { id: 'day', label: 'Day' },
  { id: 'week', label: 'Week' },
  { id: 'month', label: 'Month' },
  { id: 'year', label: 'Year' },
];

export default [
  defineGallery({
    name: 'SegmentedControl',
    options: SegmentedControl.options,
    render: () => <SegmentedControl label="Range" items={ranges} defaultSelectedKey="week" />,
    extras: [
      {
        label: 'With icons and a visible label',
        render: () => (
          <SegmentedControl
            label="Show tasks as"
            isLabelVisible
            items={[
              { id: 'list', label: 'List', icon: 'tasks' },
              { id: 'calendar', label: 'Calendar', icon: 'calendar' },
            ]}
            defaultSelectedKey="list"
          />
        ),
      },
      {
        label: 'Five segments',
        render: () => (
          <SegmentedControl
            label="Priority"
            items={[
              { id: '1', label: 'Lowest' },
              { id: '2', label: 'Low' },
              { id: '3', label: 'Normal' },
              { id: '4', label: 'High' },
              { id: '5', label: 'Highest' },
            ]}
            defaultSelectedKey="3"
          />
        ),
      },
      {
        label: 'Disabled',
        render: () => <SegmentedControl label="Range" items={ranges} defaultSelectedKey="day" isDisabled />,
      },
    ],
  }),
];
