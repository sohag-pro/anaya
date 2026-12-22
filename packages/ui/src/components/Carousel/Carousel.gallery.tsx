import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Text } from '../Text/Text';
import { Carousel } from './Carousel';

const items = [
  'Review PR #877 in acme/api',
  'Approve the plan for the backup mission',
  'Reply to Alex about Friday',
  'Renew the example.com domain',
  'Check the router firmware',
];

export default [
  defineGallery({
    name: 'Carousel',
    options: Carousel.options,
    render: () => (
      <Carousel ariaLabel="Needs you">
        {items.map((item) => (
          <Card key={item}>
            <Text>{item}</Text>
          </Card>
        ))}
      </Carousel>
    ),
  }),
];
