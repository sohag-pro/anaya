import { useMemo } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import { parseDate, type CalendarDate } from '@internationalized/date';
import { Banner, Card, Columns, Link, MonthGrid, Page, PageHeader, Section, Stack, Text } from '@anaya/ui';
import { byDay, dayMark, type CalendarItem } from '@/domain/calendar';
import { formatDay } from '@/lib/format';
import { CalendarItems } from '@/patterns/CalendarItems';
import { useLive } from '@/lib/live';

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

export default function CalendarIndex() {
  useLive(['calendar']);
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
              <CalendarItems items={chosen} timezone={timezone} />
            ) : (
              <Text color="secondary">Nothing on this day.</Text>
            )}
          </Section>
        </Columns>
        <Section title="Coming up">
          {upcoming.length ? (
            <CalendarItems items={upcoming} timezone={timezone} withDay />
          ) : (
            <Text color="secondary">Nothing in the next 30 days.</Text>
          )}
        </Section>
      </Stack>
    </Page>
  );
}
