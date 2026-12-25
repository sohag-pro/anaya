import { router } from '@inertiajs/react';
import { List, ListRow, Symbol } from '@anaya/ui';
import { detailLine, kindHue, kindIcon, type CalendarItem } from '../domain/calendar';
import { formatDay } from '../lib/format';

function href(item: CalendarItem): string {
  return item.kind === 'task' ? '/tasks' : '/tasks?view=deadlines';
}

/** Events, deadlines and dated tasks as rows; `withDay` adds the day for lists that span days. */
export function CalendarItems({
  items,
  timezone,
  withDay,
}: {
  items: CalendarItem[];
  timezone: string;
  withDay?: boolean;
}) {
  return (
    <List>
      {items.map((item) => (
        <ListRow
          key={item.key}
          leading={<Symbol icon={kindIcon[item.kind]} hue={kindHue[item.kind]} />}
          title={item.title}
          subtitle={
            withDay ? `${formatDay(item.at, timezone)} · ${detailLine(item, timezone)}` : detailLine(item, timezone)
          }
          onPress={() => router.visit(href(item))}
        />
      ))}
    </List>
  );
}
