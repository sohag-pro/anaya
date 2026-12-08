import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Text } from '../Text/Text';
import { Card } from './Card';
import { CardHeader } from './CardHeader';

export default [
  defineGallery({
    name: 'Card',
    options: Card.options,
    onBackdrop: true,
    render: () => (
      <Card>
        <CardHeader title="Needs you" subtitle="3 decisions are waiting" actions={<Button>Show all</Button>} />
        <Text>Two invoices and one calendar change need a decision before Friday.</Text>
      </Card>
    ),
    extras: [
      {
        label: 'Without a header',
        render: () => (
          <Card>
            <Text>A card holds any content. Without a header it has no accessible name.</Text>
          </Card>
        ),
      },
      {
        label: 'Long title',
        render: () => (
          <Card>
            <CardHeader
              title="Review the quarterly budget with the whole team before the planning meeting on Thursday"
              subtitle="Donaudampfschifffahrtsgesellschaftskapitaensmuetze"
              actions={<Button>Open</Button>}
            />
          </Card>
        ),
      },
      {
        label: 'Long action',
        render: () => (
          <Card>
            <CardHeader
              title="Weekly review"
              subtitle="12 tasks are open"
              actions={<Button>Approve and start the weekly review of every open task</Button>}
            />
          </Card>
        ),
      },
    ],
  }),
];
