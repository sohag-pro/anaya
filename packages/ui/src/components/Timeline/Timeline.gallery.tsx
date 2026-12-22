import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Timeline } from './Timeline';

export default [
  defineGallery({
    name: 'Timeline',
    options: Timeline.options,
    render: () => (
      <Card>
        <Timeline
          events={[
            { id: 'merge', title: 'PR #880 merged into acme/api', when: '18 min ago', hue: 'purple' },
            { id: 'backup', title: 'Backup finished', when: '23 min ago', hue: 'green' },
            { id: 'review', title: 'Review posted on PR #877', when: '1 hr ago', hue: 'orange' },
            { id: 'power', title: 'Power restored after a 14 min outage', when: 'Saturday' },
          ]}
        />
      </Card>
    ),
  }),
];
