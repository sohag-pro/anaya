import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { Icon } from '../../icons/Icon';
import { Card } from '../Card/Card';
import { CheckCircle } from '../CheckCircle/CheckCircle';
import { Symbol } from '../Symbol/Symbol';
import { List } from './List';
import { ListRow } from './ListRow';

function Rows({ dividers }: { dividers: 'hairline' | 'none' }) {
  const [done, setDone] = useState(false);
  return (
    <Card>
      <List dividers={dividers}>
        <ListRow leading={<Symbol icon="check-circle" hue="green" />} title="Water the plants" subtitle="Today" />
        <ListRow
          leading={<CheckCircle checked={done} onChange={setDone} label="Send the invoice" />}
          title="Send the invoice"
        />
        <ListRow
          leading={<Symbol icon="check-circle" hue="blue" />}
          title="Open the inbox"
          trailing={<Icon name="chevron-right" />}
          onPress={() => undefined}
        />
      </List>
    </Card>
  );
}

export default [
  defineGallery({
    name: 'List',
    options: List.options,
    render: ({ dividers }) => <Rows dividers={dividers} />,
  }),
];
