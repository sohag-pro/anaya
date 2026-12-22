import { useState } from 'react';
import { CheckCircle, List, ListRow, Symbol, Text } from '@anaya/ui';
import type { TodayItem } from '../content/overview';

export function TodayList({ items }: { items: TodayItem[] }) {
  const [done, setDone] = useState<ReadonlySet<string>>(new Set());
  const tick = (id: string, checked: boolean) =>
    setDone((current) => {
      const next = new Set(current);
      if (checked) next.add(id);
      else next.delete(id);
      return next;
    });
  return (
    <List>
      {items.map((item) => (
        <ListRow
          key={item.id}
          leading={
            item.icon ? (
              <Symbol icon={item.icon} hue={item.hue ?? 'gray'} size="sm" />
            ) : (
              <CheckCircle label={`Complete ${item.title}`} checked={done.has(item.id)} onChange={(checked) => tick(item.id, checked)} />
            )
          }
          title={item.title}
          trailing={<Text variant="subheadline" color={item.tone ?? 'secondary'}>{item.when}</Text>}
        />
      ))}
    </List>
  );
}
