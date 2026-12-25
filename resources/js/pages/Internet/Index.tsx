import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  DayStrip,
  Dot,
  Form,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Text,
  TextField,
  useShell,
} from '@anaya/ui';
import {
  filterDevices,
  speedCap,
  speedLine,
  statusLabel,
  uplinkDayTone,
  uplinkLabel,
  uplinkTone,
  type Device,
  type DeviceFilter,
  type Outage,
  type SpeedTest,
  type Uplink,
  type UplinkDay,
  type UplinkDetail,
} from '@/domain/internet';
import { formatDateTime, formatDuration, formatPercent, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface RouterHealth {
  board: string | null;
  version: string | null;
  uptimeSeconds: number | null;
  cpuLoad: number | null;
  checkedAt: string;
}

interface Props {
  configured: boolean;
  monitoring: boolean;
  writes: boolean;
  router: RouterHealth | null;
  uplinks: Uplink[];
  tests: SpeedTest[];
  counts: { all: number; new: number; known: number; blocked: number };
  devices: Device[];
  presets: number[];
  detail: UplinkDetail | null;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

const seconds = (from: string, to: Date) => Math.max(0, (to.getTime() - new Date(from).getTime()) / 1000);

function uplinkLine(uplink: Uplink, now: Date): string {
  if (uplink.state === 'down') {
    const since = uplink.downSince ? `Down for ${formatDuration(seconds(uplink.downSince, now))}` : 'Down';
    return uplink.reason ? `${since} · ${uplink.reason}` : since;
  }
  if (uplink.state === 'unknown') return `Last checked ${formatRelative(uplink.checkedAt, now)}`;
  const parts: string[] = [uplinkLabel[uplink.state]];
  if (uplink.rtt !== null) parts.push(`${Math.round(uplink.rtt)} ms`);
  if (uplink.loss) parts.push(`${uplink.loss}% loss`);
  if (!uplink.routeEnabled) parts.push('Route turned off by failover');
  return parts.join(' · ');
}

function headline(uplinks: Uplink[], now: Date): string | undefined {
  const down = uplinks.filter((uplink) => uplink.state === 'down');
  const active = uplinks.find((uplink) => uplink.state === 'active');
  if (down.length && active) return `${down.map((u) => u.link).join(', ')} down · online through ${active.link}`;
  if (down.length) return `${down.map((u) => u.link).join(', ')} down`;
  if (active)
    return active.rtt !== null
      ? `Online through ${active.link} · ${Math.round(active.rtt)} ms`
      : `Online through ${active.link}`;
  const first = uplinks[0];
  return first ? uplinkLine(first, now) : undefined;
}

export default function InternetIndex() {
  useLive(['internet']);
  const props = usePage<Props>().props;
  const { configured, monitoring, writes, uplinks, tests, counts, devices, detail, status, error } = props;
  const [now] = useState(() => new Date());
  // Notifications link to a device, or to the new ones.
  const [linked] = useState(() => new URLSearchParams(window.location.search));
  const [filter, setFilter] = useState<DeviceFilter>(() => {
    const wanted = linked.get('filter');
    return wanted === 'new' || wanted === 'known' || wanted === 'blocked' ? wanted : 'all';
  });
  const [query, setQuery] = useState('');
  const [openId, setOpenId] = useState<number | null>(() => Number(linked.get('device')) || null);
  const [busy, setBusy] = useState<'sweep' | 'speed' | null>(null);
  const open = devices.find((device) => device.id === openId) ?? null;

  const post = (url: string, kind: 'sweep' | 'speed') => {
    setBusy(kind);
    router.post(url, {}, { ...keep, onFinish: () => setBusy(null) });
  };
  const save = (values: Partial<{ monitoring: boolean; writes: boolean }>) =>
    router.put('/settings/internet', values, keep);
  const openLink = (link: string) => router.get('/internet', { link }, { ...keep, only: ['detail'] });
  const closeLink = () => router.get('/internet', {}, { ...keep, only: ['detail'] });

  if (!configured) {
    return (
      <Page width="readable">
        <Head title="Internet" />
        <PageHeader title="Internet" />
        <Banner tone="info" title="Connect your MikroTik router">
          Internet watches the devices on your network and the uplinks to the internet through the RouterOS REST API.
          Set MIKROTIK_HOST, MIKROTIK_USER and MIKROTIK_PASSWORD in the server&rsquo;s environment, then restart the
          app.
        </Banner>
      </Page>
    );
  }

  const shown = filterDevices(devices, filter, query);

  return (
    <Page width="readable">
      <Head title="Internet" />
      <PageHeader
        title="Internet"
        subtitle={headline(uplinks, now)}
        actions={
          <Button variant="secondary" onPress={() => post('/internet/speedtest', 'speed')} isDisabled={busy !== null}>
            {busy === 'speed' ? 'Testing…' : 'Test speed'}
          </Button>
        }
      />
      <Stack gap="section">
        {error ? <Banner tone="critical">{error}</Banner> : status ? <Banner tone="success">{status}</Banner> : null}
        {!writes ? (
          <Banner
            tone="info"
            title="Router changes are off"
            action={
              <Button variant="tinted" size="sm" onPress={() => save({ writes: true })}>
                Turn on
              </Button>
            }
          >
            Allow, block and speed limits won&rsquo;t touch the router until you turn changes back on.
          </Banner>
        ) : null}

        <Section title="Uplinks" count={uplinks.length || undefined}>
          {uplinks.length === 0 ? (
            <Text as="p" color="secondary">
              No uplinks checked yet. Anaya checks each default route on the router every minute.
            </Text>
          ) : (
            <List>
              {uplinks.map((uplink) => (
                <ListRow
                  key={uplink.link}
                  leading={<Dot tone={uplinkTone[uplink.state]} label={uplinkLabel[uplink.state]} />}
                  title={uplink.link}
                  subtitle={uplinkLine(uplink, now)}
                  trailing={
                    uplink.uptime24h !== null ? (
                      <Text variant="subheadline" color="secondary" numeric>
                        {formatPercent(uplink.uptime24h)}
                      </Text>
                    ) : undefined
                  }
                  onPress={() => openLink(uplink.link)}
                />
              ))}
            </List>
          )}
        </Section>

        <Speed tests={tests} now={now} />

        <Section title="Devices" count={counts.all || undefined}>
          <Stack gap="md">
            <Row gap="sm" align="center" justify="between" wrap>
              <SegmentedControl
                label="Show"
                items={[
                  { id: 'all', label: 'All' },
                  { id: 'new', label: counts.new ? `New (${counts.new})` : 'New' },
                  { id: 'known', label: 'Allowed' },
                  { id: 'blocked', label: 'Blocked' },
                ]}
                selectedKey={filter}
                onSelectionChange={(key) => setFilter(key as DeviceFilter)}
              />
              <SearchField
                variant="inline"
                aria-label="Search devices"
                placeholder="Search"
                value={query}
                onChange={setQuery}
              />
            </Row>
            {devices.length === 0 ? (
              <Text as="p" color="secondary">
                No devices yet. Anaya reads the router every minute, or check now.
              </Text>
            ) : shown.length === 0 ? (
              <Text as="p" color="secondary">
                {filter === 'new' && !query
                  ? 'Nothing new on the network.'
                  : 'Nothing matches. Clear the search or the filter.'}
              </Text>
            ) : (
              <List>
                {shown.map((device) => (
                  <DeviceRow key={device.id} device={device} now={now} onOpen={() => setOpenId(device.id)} />
                ))}
              </List>
            )}
            <Row gap="sm" align="center" wrap>
              <Button variant="tinted" onPress={() => post('/internet/sweep', 'sweep')} isDisabled={busy !== null}>
                {busy === 'sweep' ? 'Checking…' : 'Check now'}
              </Button>
              <Text variant="footnote" color="secondary">
                {monitoring
                  ? 'Anaya reads the router every minute and tells you when a new device joins.'
                  : 'Watching is off. Devices only update when you check.'}
              </Text>
            </Row>
          </Stack>
        </Section>

        <Section title="Settings">
          <Form aria-label="Internet settings">
            <Stack gap="md">
              <Switch
                isSelected={monitoring}
                onChange={(value) => save({ monitoring: value })}
                description="Read the router every minute and alert on new devices."
              >
                Watch for new devices
              </Switch>
              <Switch
                isSelected={writes}
                onChange={(value) => save({ writes: value })}
                description="Off makes Internet read-only: allow, block and speed limits never reach the router."
              >
                Let Anaya change the router
              </Switch>
            </Stack>
          </Form>
        </Section>
      </Stack>

      <Sheet
        isOpen={open !== null}
        onOpenChange={(isOpen) => !isOpen && setOpenId(null)}
        title={open?.name ?? 'Device'}
      >
        {open ? (
          <DeviceDetail
            key={open.id}
            device={open}
            presets={props.presets}
            now={now}
            onForgotten={() => setOpenId(null)}
          />
        ) : null}
      </Sheet>
      <Sheet
        isOpen={detail !== null}
        onOpenChange={(isOpen) => !isOpen && closeLink()}
        title={detail?.link ?? 'Uplink'}
        size="lg"
      >
        {detail ? <LinkDetail detail={detail} now={now} /> : null}
      </Sheet>
    </Page>
  );
}

function DeviceRow({ device, now, onOpen }: { device: Device; now: Date; onOpen: () => void }) {
  const cap = speedCap(device);
  const parts = [device.ip, device.vendor !== device.name ? device.vendor : null, device.port].filter(Boolean);
  if (!device.online) parts.push(`Seen ${formatRelative(device.lastSeenAt, now)}`);
  return (
    <ListRow
      leading={<Dot tone={device.online ? 'success' : 'neutral'} label={device.online ? 'Online' : 'Offline'} />}
      title={device.name}
      subtitle={parts.join(' · ') || device.mac}
      trailing={
        device.status === 'new' ? (
          <StatusLabel tone="warning" label="New" />
        ) : device.status === 'blocked' ? (
          <StatusLabel tone="critical" label="Blocked" />
        ) : cap ? (
          <Text variant="footnote" color="secondary">
            {cap}
          </Text>
        ) : undefined
      }
      onPress={onOpen}
    />
  );
}

function Speed({ tests, now }: { tests: SpeedTest[]; now: Date }) {
  const latest = tests.find((test) => test.error === null);
  const earlier = tests.filter((test) => test !== latest).slice(0, 5);
  return (
    <Section title="Speed">
      {tests.length === 0 ? (
        <Text as="p" color="secondary">
          No tests yet. Anaya tests the active uplink every few hours when it&rsquo;s idle, or test now.
        </Text>
      ) : (
        <Stack gap="sm">
          {latest ? (
            <Stack gap="xs">
              <Text variant="title-3" numeric>{`${speedLine(latest)} Mb/s`}</Text>
              <Text variant="subheadline" color="secondary">
                {[
                  latest.link,
                  latest.ping !== null ? `${latest.ping} ms ping` : null,
                  formatRelative(latest.testedAt, now),
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </Text>
            </Stack>
          ) : null}
          {earlier.length ? (
            <List>
              {earlier.map((test) => (
                <ListRow
                  key={test.id}
                  leading={test.error ? <Dot tone="critical" label="Failed" /> : undefined}
                  title={test.error ? 'Failed' : `${speedLine(test)} Mb/s`}
                  subtitle={[
                    formatDateTime(test.testedAt),
                    test.link,
                    test.trigger === 'manual' ? 'Run by you' : null,
                    test.error,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                  trailing={
                    test.ping !== null ? (
                      <Text variant="footnote" color="secondary" numeric>
                        {`${test.ping} ms`}
                      </Text>
                    ) : undefined
                  }
                />
              ))}
            </List>
          ) : null}
        </Stack>
      )}
    </Section>
  );
}

function DeviceDetail({
  device,
  presets,
  now,
  onForgotten,
}: {
  device: Device;
  presets: number[];
  now: Date;
  onForgotten: () => void;
}) {
  const [name, setName] = useState(device.label ?? device.name);
  const [confirm, setConfirm] = useState<'block' | 'forget' | null>(null);
  const act = (action: string, done?: () => void) =>
    router.post(`/internet/devices/${device.id}/${action}`, {}, { ...keep, onSuccess: done });
  const cap = device.speedDownKbps === null ? 'none' : String(Math.round(device.speedDownKbps / 1024));

  if (confirm) {
    return (
      <Stack gap="lg">
        <Text>
          {confirm === 'block'
            ? `${device.name} (${device.mac}) won't be able to use the network until you unblock it.`
            : `Anaya forgets ${device.name} and drops its lease. If it comes back, it shows up as new.`}
        </Text>
        <Row gap="sm">
          <Button
            variant="primary"
            tone="critical"
            onPress={() => (confirm === 'block' ? act('block', () => setConfirm(null)) : act('forget', onForgotten))}
          >
            {confirm === 'block' ? 'Block' : 'Forget'}
          </Button>
          <Button variant="secondary" onPress={() => setConfirm(null)}>
            Cancel
          </Button>
        </Row>
      </Stack>
    );
  }

  const facts: [string, string | null][] = [
    [
      'Status',
      `${statusLabel[device.status]} · ${device.online ? 'Online' : `Seen ${formatRelative(device.lastSeenAt, now)}`}`,
    ],
    ['Address', device.ip],
    ['MAC', device.mac],
    ['Maker', device.vendor],
    ['Calls itself', device.host],
    ['Port', device.port],
    ['First seen', formatDateTime(device.firstSeenAt)],
  ];

  return (
    <Stack gap="lg">
      <Row gap="sm" wrap>
        {device.status === 'new' ? (
          <>
            <Button variant="primary" onPress={() => act('allow')}>
              Allow
            </Button>
            <Button variant="secondary" tone="critical" onPress={() => setConfirm('block')}>
              Block
            </Button>
          </>
        ) : device.status === 'known' ? (
          <Button variant="secondary" tone="critical" onPress={() => setConfirm('block')}>
            Block
          </Button>
        ) : (
          <Button variant="primary" onPress={() => act('unblock')}>
            Unblock
          </Button>
        )}
      </Row>

      <List>
        {facts
          .filter((fact): fact is [string, string] => Boolean(fact[1]))
          .map(([label, value]) => (
            <ListRow key={label} title={label} trailing={<Text color="secondary">{value}</Text>} />
          ))}
      </List>

      <Form
        aria-label="Rename"
        onSubmit={(event) => {
          event.preventDefault();
          router.post(`/internet/devices/${device.id}/rename`, { name }, keep);
        }}
      >
        <Row gap="sm" align="end">
          <TextField label="Name" value={name} onChange={setName} maxLength={60} />
          <Button type="submit" variant="tinted" isDisabled={!name.trim() || name.trim() === device.name}>
            Save
          </Button>
        </Row>
      </Form>

      {device.status !== 'blocked' ? (
        <Select
          label="Speed limit"
          description="The same cap each way."
          items={[
            { id: 'none', label: 'No limit' },
            ...presets.map((mbps) => ({ id: String(mbps), label: `${mbps} Mbps` })),
          ]}
          selectedKey={cap}
          onSelectionChange={(key) => {
            if (!key || key === cap) return;
            if (key === 'none') act('unlimit');
            else router.post(`/internet/devices/${device.id}/limit`, { mbps: Number(key) }, keep);
          }}
        />
      ) : null}

      <Row>
        <Button variant="plain" tone="critical" onPress={() => setConfirm('forget')}>
          Forget this device
        </Button>
      </Row>
    </Stack>
  );
}

function dayLabel(day: UplinkDay): string {
  const date = new Intl.DateTimeFormat(undefined, {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
  }).format(new Date(`${day.date}T12:00:00Z`));
  if (day.pct === null) return `${date}: not checked`;
  const outages = day.outages === 1 ? '1 outage' : `${day.outages} outages`;
  return day.outages ? `${date}: ${formatPercent(day.pct)} up, ${outages}` : `${date}: ${formatPercent(day.pct)} up`;
}

function outageLine(outage: Outage, now: Date): string {
  const length = formatDuration(outage.durationSeconds ?? seconds(outage.startedAt, now));
  const when = outage.endedAt
    ? `${formatDateTime(outage.startedAt)} · ${length}`
    : `Since ${formatDateTime(outage.startedAt)} · ${length} so far`;
  return outage.reason ? `${when} · ${outage.reason}` : when;
}

function LinkDetail({ detail, now }: { detail: UplinkDetail; now: Date }) {
  const span = useShell().densityComputed === 'compact' ? 30 : 90;
  const days = detail.days.slice(-span);
  return (
    <Stack gap="lg">
      <Section title="Uptime">
        <Stack gap="md">
          <DayStrip
            label={`Daily uptime, last ${span} days`}
            days={days.map((day) => ({ date: day.date, tone: uplinkDayTone(day), label: dayLabel(day) }))}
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
                    ? 'Not checked yet'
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
      <Section title="Outages" count={detail.outages.length || undefined}>
        {detail.outages.length === 0 ? (
          <Text as="p" color="secondary">
            No outages recorded. This uplink has held since Anaya started watching.
          </Text>
        ) : (
          <List>
            {detail.outages.map((outage) => (
              <ListRow
                key={outage.id}
                leading={<Dot tone={outage.endedAt ? 'neutral' : 'critical'} />}
                title={outage.endedAt ? 'Down' : 'Down now'}
                subtitle={outageLine(outage, now)}
                trailing={
                  outage.alerted ? (
                    <Text variant="footnote" color="secondary">
                      Notified
                    </Text>
                  ) : undefined
                }
              />
            ))}
          </List>
        )}
      </Section>
    </Stack>
  );
}
