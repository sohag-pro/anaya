import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  DayStrip,
  Dot,
  Link,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  SegmentedControl,
  Sheet,
  Stack,
  Text,
  useShell,
} from '@anaya/ui';
import {
  dayTone,
  groupByDomain,
  matches,
  needsAttention,
  type Monitor,
  type MonitorDetail,
  type StatusEvent,
  type UptimeDay,
} from '@/domain/services';
import { serviceLabel, serviceTone } from '@/domain/tones';
import { formatDateTime, formatDuration, formatPercent, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  configured: boolean;
  oneuptime: string | null;
  sync: { okAt: string | null; attemptedAt: string | null; error: string | null; stale: boolean };
  counts: { offline: number; degraded: number; online: number; paused: number };
  monitors: Monitor[];
  recent: StatusEvent[];
  detail: MonitorDetail | null;
  [key: string]: unknown;
}

const seconds = (from: string, to: Date | string) =>
  Math.max(0, (new Date(to).getTime() - new Date(from).getTime()) / 1000);

function stateLine(monitor: Monitor, now: Date): string {
  if (monitor.state === 'paused') return 'Paused in OneUptime';
  if (monitor.state === 'online') {
    return monitor.statusSince ? `Up for ${formatDuration(seconds(monitor.statusSince, now))}` : 'Up';
  }
  const since = monitor.downSince ?? monitor.statusSince;
  const word = monitor.state === 'offline' ? 'Down' : 'Degraded';
  return since ? `${word} for ${formatDuration(seconds(since, now))}` : word;
}

function headline(counts: Props['counts']): string {
  const parts = [`${counts.online} up`];
  if (counts.offline) parts.push(`${counts.offline} down`);
  if (counts.degraded) parts.push(`${counts.degraded} degraded`);
  if (counts.paused) parts.push(`${counts.paused} paused`);
  return parts.join(' · ');
}

export default function ServicesIndex() {
  useLive(['services']);
  const { configured, oneuptime, sync, counts, monitors, recent, detail } = usePage<Props>().props;
  const [filter, setFilter] = useState<'all' | 'attention'>('all');
  const [query, setQuery] = useState('');
  const [now] = useState(() => new Date());
  const attention = monitors.filter(needsAttention);
  const shown = monitors.filter((monitor) => (filter === 'all' || needsAttention(monitor)) && matches(monitor, query));

  const open = (monitor: Monitor) =>
    router.get('/services', { monitor: monitor.id }, { only: ['detail'], preserveState: true, preserveScroll: true });
  const close = () => router.get('/services', {}, { only: ['detail'], preserveState: true, preserveScroll: true });

  if (!configured) {
    return (
      <Page width="readable">
        <Head title="Services" />
        <PageHeader title="Services" />
        <Banner tone="info" title="Connect OneUptime to see your services">
          Services mirrors the monitors in a OneUptime project. Set ONEUPTIME_URL, ONEUPTIME_PROJECT_ID and
          ONEUPTIME_API_KEY in the server's environment, then restart the app. A read-only API key is enough.
        </Banner>
      </Page>
    );
  }

  return (
    <Page width="readable">
      <Head title="Services" />
      <PageHeader
        title="Services"
        subtitle={monitors.length ? headline(counts) : undefined}
        actions={
          oneuptime ? (
            <Button
              variant="secondary"
              icon="arrow-up-right"
              onPress={() => window.open(oneuptime, '_blank', 'noopener')}
            >
              OneUptime
            </Button>
          ) : undefined
        }
      />
      <Stack gap="section">
        {sync.stale ? (
          <Banner tone="warning" title="This may be out of date">
            {sync.error ? `The last sync failed: ${sync.error} ` : 'Anaya hasn\u2019t synced with OneUptime lately. '}
            {sync.okAt ? `Last good sync ${formatRelative(sync.okAt, now)}.` : 'It has never synced.'}
          </Banner>
        ) : null}

        {monitors.length === 0 ? (
          <Text as="p" color="secondary">
            No monitors yet. They show up here a minute after you add them in OneUptime.
          </Text>
        ) : (
          <>
            <Row gap="sm" align="center" justify="between" wrap>
              <SegmentedControl
                label="Show"
                items={[
                  { id: 'all', label: `All (${monitors.length})` },
                  {
                    id: 'attention',
                    label: attention.length ? `Needs attention (${attention.length})` : 'Needs attention',
                  },
                ]}
                selectedKey={filter}
                onSelectionChange={(key) => setFilter(key as 'all' | 'attention')}
              />
              <SearchField
                variant="inline"
                aria-label="Search services"
                placeholder="Search"
                value={query}
                onChange={setQuery}
              />
            </Row>
            {shown.length === 0 ? (
              <Text as="p" color="secondary">
                {filter === 'attention' && !query
                  ? 'Every service is up.'
                  : 'Nothing matches. Clear the search or the filter.'}
              </Text>
            ) : (
              groupByDomain(shown).map((group) => (
                <Section key={group.domain} title={group.domain} count={group.monitors.length}>
                  <List>
                    {group.monitors.map((monitor) => (
                      <ListRow
                        key={monitor.id}
                        leading={<Dot tone={serviceTone[monitor.state]} label={serviceLabel[monitor.state]} />}
                        title={monitor.name}
                        subtitle={stateLine(monitor, now)}
                        trailing={
                          monitor.uptime24h !== null ? (
                            <Text variant="subheadline" color="secondary" numeric>
                              {formatPercent(monitor.uptime24h)}
                            </Text>
                          ) : undefined
                        }
                        onPress={() => open(monitor)}
                      />
                    ))}
                  </List>
                </Section>
              ))
            )}
          </>
        )}

        {recent.length > 0 ? (
          <Section title="Recent changes">
            <EventList events={recent} now={now} showMonitor />
          </Section>
        ) : null}
      </Stack>

      <Sheet
        isOpen={detail !== null}
        onOpenChange={(isOpen) => !isOpen && close()}
        title={detail?.monitor.name ?? 'Service'}
        size="lg"
      >
        {detail ? <Detail detail={detail} now={now} /> : null}
      </Sheet>
    </Page>
  );
}

function EventList({ events, now, showMonitor = false }: { events: StatusEvent[]; now: Date; showMonitor?: boolean }) {
  return (
    <List>
      {events.map((event) => {
        const tone = event.operational ? 'success' : event.offline ? 'critical' : 'warning';
        const length = formatDuration(seconds(event.startedAt, event.endedAt ?? now));
        const title = showMonitor && event.monitor ? `${event.monitor}: ${event.status}` : event.status;
        const when = event.endedAt
          ? `${formatDateTime(event.startedAt)} · ${length}`
          : `Since ${formatDateTime(event.startedAt)} · ${length} so far`;
        return (
          <ListRow
            key={event.id}
            leading={<Dot tone={tone} />}
            title={title}
            subtitle={event.cause ? `${when} · ${event.cause}` : when}
            trailing={
              event.reported ? (
                <Text variant="footnote" color="secondary">
                  Notified
                </Text>
              ) : undefined
            }
          />
        );
      })}
    </List>
  );
}

const dayFormat = new Intl.DateTimeFormat(undefined, {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
  timeZone: 'UTC',
});

function dayLabel(day: UptimeDay): string {
  const date = dayFormat.format(new Date(`${day.date}T12:00:00Z`));
  if (day.pct === null) return `${date}: no history`;
  const outages = day.outages === 1 ? '1 outage' : `${day.outages} outages`;
  return day.outages
    ? `${date}: ${formatPercent(day.pct)} up, ${outages}, ${formatDuration(day.downSeconds)} down`
    : `${date}: ${formatPercent(day.pct)} up`;
}

function Detail({ detail, now }: { detail: MonitorDetail; now: Date }) {
  const { monitor } = detail;
  // A phone fits about a month of bars at a readable width.
  const span = useShell().densityComputed === 'compact' ? 30 : 90;
  const days = detail.days.slice(-span);
  return (
    <Stack gap="lg">
      <Stack gap="xs">
        <Row gap="xs" align="center">
          <Dot tone={serviceTone[monitor.state]} />
          <Text variant="headline">{stateLine(monitor, now)}</Text>
        </Row>
        <Text variant="subheadline" color="secondary">
          {[monitor.status, detail.kind, monitor.interval].filter(Boolean).join(' · ')}
        </Text>
        {monitor.target ? (
          <Link href={monitor.target} target="_blank" rel="noopener noreferrer">
            {monitor.target}
          </Link>
        ) : null}
      </Stack>

      <Section title="Uptime">
        <Stack gap="md">
          <DayStrip
            label={`Daily uptime, last ${span} days`}
            days={days.map((day) => ({ date: day.date, tone: dayTone(day), label: dayLabel(day) }))}
            startLabel={`${span} days ago`}
            endLabel="Today"
          />
          <List>
            {detail.windows.map((window) => (
              <ListRow
                key={window.label}
                title={window.label}
                subtitle={
                  window.pct === null
                    ? 'No history yet'
                    : window.outages
                      ? `${window.outages === 1 ? '1 outage' : `${window.outages} outages`} · ${formatDuration(window.downSeconds)} down`
                      : 'No outages'
                }
                trailing={window.pct !== null ? <Text numeric>{formatPercent(window.pct, 3)}</Text> : undefined}
              />
            ))}
          </List>
        </Stack>
      </Section>

      {detail.events.length ? (
        <Section title="Status history">
          <EventList events={detail.events} now={now} />
        </Section>
      ) : null}

      <Row>
        <Button variant="tinted" icon="arrow-up-right" onPress={() => window.open(detail.link, '_blank', 'noopener')}>
          Open in OneUptime
        </Button>
      </Row>
    </Stack>
  );
}
