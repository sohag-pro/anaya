import { useMemo } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import { parseDate, type CalendarDate } from '@internationalized/date';
import {
  Banner,
  Card,
  Columns,
  Link,
  List,
  ListRow,
  MonthGrid,
  Page,
  PageHeader,
  Section,
  Stack,
  Symbol,
  Text,
} from '@anaya/ui';
import { byDay, dayMark, detailLine, kindHue, kindIcon, type CalendarItem } from '@/domain/calendar';
import { formatDay } from '@/lib/format';

interface Props {
  today: string;
  month: string;
  selected: string;
  timezone: string;
  items: CalendarItem[];
  upcoming: CalendarItem[];
  feeds: number;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true } as const;

function href(item: CalendarItem): string {
  return item.kind === 'task' ? '/tasks' : '/tasks?view=deadlines';
}

export default function CalendarIndex() {
  const { today, month, selected, timezone, items, upcoming, feeds } = usePage<Props>().props;
  const days = useMemo(() => byDay(items), [items]);
  const marks = useMemo(
    () => Object.fromEntries([...days.entries()].map(([day, list]) => [day, dayMark(list)])),
    [days],
  );
  const chosen = days.get(selected) ?? [];
  const go = (day: CalendarDate) => router.get('/calendar', { day: day.toString() }, keep);
  const focus = (day: CalendarDate) => {
    const next = `${day.year}-${String(day.month).padStart(2, '0')}`;
    if (next !== month) router.get('/calendar', { day: day.toString() }, keep);
  };

  return (
    <Page>
      <Head title="Calendar" />
      <PageHeader title="Calendar" subtitle="Events, deadlines and dated tasks together." />
      <Stack gap="section">
        {feeds === 0 ? (
          <Banner tone="info" title="Add a calendar feed">
            Calendar shows events from your calendar feeds and tasks with a due date. Add a feed under{' '}
            <Link href="/settings/deadlines">Settings, Deadlines</Link>.
          </Banner>
        ) : null}
        <Columns>
          <Card>
            <MonthGrid
              label="Calendar"
              focusedDate={parseDate(selected)}
              onFocusChange={focus}
              value={parseDate(selected)}
              onChange={go}
              marks={marks}
              today={parseDate(today)}
            />
          </Card>
          <Section title={formatDay(`${selected}T12:00:00Z`, timezone)} count={chosen.length || undefined}>
            {chosen.length ? (
              <ItemList items={chosen} timezone={timezone} />
            ) : (
              <Text color="secondary">Nothing on this day.</Text>
            )}
          </Section>
        </Columns>
        <Section title="Coming up">
          {upcoming.length ? (
            <ItemList items={upcoming} timezone={timezone} withDay />
          ) : (
            <Text color="secondary">Nothing in the next 30 days.</Text>
          )}
        </Section>
      </Stack>
    </Page>
  );
}

function ItemList({ items, timezone, withDay }: { items: CalendarItem[]; timezone: string; withDay?: boolean }) {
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
