import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Badge,
  Banner,
  Button,
  Dot,
  Grid,
  List,
  ListRow,
  Page,
  PageHeader,
  ProgressBar,
  Row,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  Tile,
  useShell,
} from '@anaya/ui';
import {
  alertTone,
  appTone,
  formatByteRate,
  formatBytes,
  formatKilobits,
  formatLoad,
  levelTone,
  limits,
  memoryPercent,
  poolPercent,
  poolTone,
  seriousAlerts,
  stateLabel,
  type App,
  type Instance,
  type Pool,
  type Snapshot,
} from '@/domain/server';
import { formatDuration, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Check {
  ok: boolean;
  reason: string | null;
  error: string | null;
  checkedAt: string | null;
  okAt: string | null;
  stale: boolean;
}

interface Props {
  configured: boolean;
  snapshot: Snapshot | null;
  check: Check;
  [key: string]: unknown;
}

const ALERTS_SHOWN = 5;

const toneWord = { critical: 'High', warning: 'Elevated', success: 'Normal', info: 'Normal', neutral: 'No reading' };

function staleText(check: Check, now: Date): string {
  const cause =
    check.reason === 'unreachable'
      ? `The NAS didn\u2019t answer: ${check.error ?? 'no reply.'} `
      : check.error
        ? `The last check failed: ${check.error} `
        : 'Anaya hasn\u2019t checked the NAS lately. ';
  return cause + (check.okAt ? `Last good check ${formatRelative(check.okAt, now)}.` : 'It has never answered.');
}

export default function ServerIndex() {
  useLive(['server']);
  const { configured, snapshot, check } = usePage<Props>().props;
  const [refreshing, setRefreshing] = useState(false);
  const [openApp, setOpenApp] = useState<App | null>(null);
  const [now] = useState(() => new Date());

  const refresh = () => {
    setRefreshing(true);
    router.post('/server/refresh', {}, { preserveScroll: true, onFinish: () => setRefreshing(false) });
  };

  if (!configured) {
    return (
      <Page width="readable">
        <Head title="Server" />
        <PageHeader title="Server" />
        <Banner tone="info" title="Connect TrueNAS to see your server">
          Server shows the health of a TrueNAS SCALE box: its pools, disks, alerts and apps. Set TRUENAS_HOST and
          TRUENAS_API_KEY in the server&rsquo;s environment, then restart the app. A key from a read-only administrator
          is enough.
        </Banner>
      </Page>
    );
  }

  const system = snapshot?.system;
  const subtitle = system
    ? [
        system.hostname,
        system.version ? `TrueNAS ${system.version}` : null,
        system.uptimeSeconds ? `Up ${formatDuration(system.uptimeSeconds)}` : null,
      ]
        .filter(Boolean)
        .join(' · ')
    : undefined;

  return (
    <Page width="readable">
      <Head title="Server" />
      <PageHeader
        title="Server"
        subtitle={subtitle}
        actions={
          <Button variant="secondary" onPress={refresh} isDisabled={refreshing}>
            {refreshing ? 'Checking…' : 'Check now'}
          </Button>
        }
      />
      <Stack gap="section">
        {check.stale && check.checkedAt ? (
          <Banner tone="warning" title="This may be out of date">
            {staleText(check, now)}
          </Banner>
        ) : null}

        {!snapshot ? (
          <Text as="p" color="secondary">
            {check.checkedAt
              ? 'The NAS hasn\u2019t answered yet. Anaya asks every five minutes, or check now.'
              : 'No check yet. Anaya asks the NAS every five minutes, or check now.'}
          </Text>
        ) : (
          <>
            <Health snapshot={snapshot} />
            <Alerts snapshot={snapshot} now={now} />
            <Storage snapshot={snapshot} now={now} />
            <Apps snapshot={snapshot} onOpen={setOpenApp} />
            <Containers instances={snapshot.instances} probe={snapshot.probe} />
            {check.checkedAt ? (
              <Text as="p" variant="footnote" color="secondary">
                Checked {formatRelative(check.checkedAt, now)}. Anaya asks the NAS every five minutes.
              </Text>
            ) : null}
          </>
        )}
      </Stack>

      <Sheet
        isOpen={openApp !== null}
        onOpenChange={(isOpen) => !isOpen && setOpenApp(null)}
        title={openApp?.name ?? 'App'}
      >
        {openApp ? <AppDetail app={openApp} /> : null}
      </Sheet>
    </Page>
  );
}

function Health({ snapshot }: { snapshot: Snapshot }) {
  const { cpu, temperature, memory, network, system } = snapshot;
  const memoryUsed = memoryPercent(memory);
  const cpuTone = levelTone(cpu.now, limits.cpu);
  const memoryTone = levelTone(memoryUsed, limits.memory);
  const heatTone = levelTone(temperature.now, limits.temperature);
  // Two tiles a row: the narrow minimum fits two on a phone, the wide one two beside the sidebar.
  const compact = useShell().densityComputed === 'compact';
  const flag = (tone: keyof typeof toneWord) =>
    tone === 'warning' || tone === 'critical' ? <Dot tone={tone} label={toneWord[tone]} /> : undefined;

  return (
    <Section title="Health">
      <Grid min={compact ? 'sm' : 'md'}>
        <Tile
          symbol={<Symbol icon="cpu" hue="indigo" />}
          label="Processor"
          value={cpu.now !== null ? formatLoad(cpu.now) : 'No reading'}
          status={flag(cpuTone)}
          detail={system.load.length ? `Load ${system.load.join(' · ')}` : undefined}
        />
        <Tile
          symbol={<Symbol icon="memory" hue="purple" />}
          label="Memory"
          value={memoryUsed !== null ? formatLoad(memoryUsed) : 'No reading'}
          status={flag(memoryTone)}
          detail={
            memory.used !== null
              ? `${formatBytes(memory.used)} of ${formatBytes(memory.total)}${memory.arc !== null ? ` · cache ${formatBytes(memory.arc)}` : ''}`
              : undefined
          }
        />
        <Tile
          symbol={<Symbol icon="temperature" hue="orange" />}
          label="Temperature"
          value={temperature.now !== null ? `${Math.round(temperature.now)} °C` : 'No reading'}
          status={flag(heatTone)}
          detail="Processor"
        />
        <Tile
          symbol={<Symbol icon="transfer" hue="teal" />}
          label={network.interface ? `Network · ${network.interface}` : 'Network'}
          value={network.rx !== null ? `${formatKilobits(network.rx)} in` : 'No reading'}
          detail={network.tx !== null ? `${formatKilobits(network.tx)} out` : undefined}
        />
      </Grid>
    </Section>
  );
}

function Alerts({ snapshot, now }: { snapshot: Snapshot; now: Date }) {
  const { alerts } = snapshot;
  if (alerts.length === 0) {
    return (
      <Section title="Alerts">
        <List>
          <ListRow leading={<Dot tone="success" />} title="No open alerts" subtitle="TrueNAS has nothing to report." />
        </List>
      </Section>
    );
  }
  const serious = seriousAlerts(alerts);
  const hidden = alerts.length - ALERTS_SHOWN;
  return (
    <Section title="Alerts" count={alerts.length}>
      <Stack gap="sm">
        {serious ? (
          <Banner tone="critical">{serious === 1 ? '1 alert needs you.' : `${serious} alerts need you.`}</Banner>
        ) : null}
        <List>
          {alerts.slice(0, ALERTS_SHOWN).map((alert, index) => (
            <ListRow
              key={`${alert.level}-${alert.at ?? 0}-${index}`}
              leading={<Dot tone={alertTone(alert.level)} label={stateLabel(alert.level)} />}
              title={alert.text || stateLabel(alert.level)}
              subtitle={
                alert.at
                  ? `${stateLabel(alert.level)} · ${formatRelative(new Date(alert.at * 1000).toISOString(), now)}`
                  : stateLabel(alert.level)
              }
            />
          ))}
        </List>
        {hidden > 0 ? (
          <Text as="p" variant="footnote" color="secondary">
            {hidden === 1 ? '1 more alert in TrueNAS.' : `${hidden} more alerts in TrueNAS.`}
          </Text>
        ) : null}
      </Stack>
    </Section>
  );
}

function scanLine(pool: Pool, now: Date): string | null {
  const scan = pool.scan;
  if (!scan?.function) return null;
  const name = scan.function === 'RESILVER' ? 'Resilver' : 'Scrub';
  if (scan.state === 'SCANNING') return `${name} running${scan.percent !== null ? `, ${scan.percent}% done` : ''}`;
  if (!scan.endedAt) return null;
  const errors = scan.errors === 1 ? '1 error' : scan.errors ? `${scan.errors} errors` : 'no errors';
  return `Last ${name.toLowerCase()} ${formatRelative(new Date(scan.endedAt * 1000).toISOString(), now)}, ${errors}`;
}

function Storage({ snapshot, now }: { snapshot: Snapshot; now: Date }) {
  const { pools, disks } = snapshot;
  return (
    <>
      <Section title="Storage" count={pools.length || undefined}>
        {pools.length === 0 ? (
          <Text as="p" color="secondary">
            No pools imported.
          </Text>
        ) : (
          <List>
            {pools.map((pool) => {
              const tone = poolTone(pool);
              const percent = poolPercent(pool);
              const scan = scanLine(pool, now);
              return (
                <ListRow
                  key={pool.name}
                  title={pool.name}
                  subtitle={
                    <Stack gap="xs">
                      <ProgressBar
                        value={percent}
                        label={`${pool.name}, ${Math.round(percent)}% used`}
                        tone={tone === 'success' ? undefined : tone}
                      />
                      <span>
                        {`${formatBytes(pool.used)} used · ${formatBytes(pool.free)} free · ${formatBytes(pool.size)}`}
                        {scan ? ` · ${scan}` : ''}
                      </span>
                    </Stack>
                  }
                  trailing={
                    pool.status === 'ONLINE' && pool.healthy ? (
                      <Text variant="subheadline" color="secondary" numeric>
                        {`${Math.round(percent)}%`}
                      </Text>
                    ) : (
                      <StatusLabel tone="critical" label={stateLabel(pool.status)} />
                    )
                  }
                />
              );
            })}
          </List>
        )}
      </Section>

      {disks.length > 0 ? (
        <Section title="Disks" count={disks.length}>
          <List>
            {disks.map((disk) => {
              const tone = levelTone(disk.temperature, limits.disk);
              return (
                <ListRow
                  key={disk.name}
                  leading={<Symbol icon="drive" hue="gray" size="sm" />}
                  title={[disk.brand, disk.model].filter(Boolean).join(' ') || disk.name}
                  subtitle={[disk.name, formatBytes(disk.size), disk.pool ?? 'Boot or spare'].join(' · ')}
                  trailing={
                    disk.temperature !== null ? (
                      <Row gap="xs" align="center">
                        {tone === 'warning' || tone === 'critical' ? <Dot tone={tone} label={toneWord[tone]} /> : null}
                        <Text variant="subheadline" color="secondary" numeric>
                          {`${Math.round(disk.temperature)} °C`}
                        </Text>
                      </Row>
                    ) : undefined
                  }
                />
              );
            })}
          </List>
        </Section>
      ) : null}
    </>
  );
}

function Apps({ snapshot, onOpen }: { snapshot: Snapshot; onOpen: (app: App) => void }) {
  const { apps, docker } = snapshot;
  const running = apps.filter((app) => app.state === 'RUNNING').length;
  return (
    <Section title="Apps" count={apps.length || undefined}>
      <Stack gap="sm">
        {docker.status !== 'RUNNING' ? (
          <Banner tone="warning" title={`The app engine is ${stateLabel(docker.status).toLowerCase()}`}>
            {docker.description ?? 'Apps can\u2019t run until it starts.'}
          </Banner>
        ) : null}
        {apps.length === 0 ? (
          <Text as="p" color="secondary">
            No apps installed.
          </Text>
        ) : (
          <>
            <Text as="p" variant="footnote" color="secondary">
              {`${running} of ${apps.length} running`}
            </Text>
            <List>
              {apps.map((app) => (
                <ListRow
                  key={app.name}
                  leading={<Dot tone={appTone(app.state)} label={stateLabel(app.state)} />}
                  title={app.name}
                  subtitle={[
                    stateLabel(app.state),
                    app.version ? `Version ${app.version}` : null,
                    app.containers.length === 0
                      ? null
                      : app.containers.length === 1
                        ? '1 container'
                        : `${app.containers.length} containers`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                  trailing={app.update ? <Badge label="Update available">Update</Badge> : undefined}
                  onPress={() => onOpen(app)}
                />
              ))}
            </List>
          </>
        )}
      </Stack>
    </Section>
  );
}

function AppDetail({ app }: { app: App }) {
  return (
    <Stack gap="lg">
      <Stack gap="xs">
        <Row gap="xs" align="center">
          <Dot tone={appTone(app.state)} />
          <Text variant="headline">{stateLabel(app.state)}</Text>
        </Row>
        <Text variant="subheadline" color="secondary">
          {[
            app.version ? `Version ${app.version}` : null,
            app.custom ? 'Custom app' : null,
            app.update ? 'Update available' : null,
          ]
            .filter(Boolean)
            .join(' · ') || 'TrueNAS app'}
        </Text>
      </Stack>
      <Section title="Containers" count={app.containers.length || undefined}>
        {app.containers.length === 0 ? (
          <Text as="p" color="secondary">
            No containers running.
          </Text>
        ) : (
          <List>
            {app.containers.map((container) => (
              <ListRow
                key={container.id || container.name}
                leading={
                  <Dot
                    tone={container.state === 'running' ? 'success' : 'warning'}
                    label={stateLabel(container.state)}
                  />
                }
                title={container.name}
                subtitle={[container.image, ...container.ports].filter(Boolean).join(' · ')}
                trailing={
                  <Text variant="footnote" color="secondary" numeric>
                    {container.id}
                  </Text>
                }
              />
            ))}
          </List>
        )}
      </Section>
      {app.portal ? (
        <Row>
          <Button
            variant="tinted"
            icon="arrow-up-right"
            onPress={() => window.open(app.portal ?? '', '_blank', 'noopener')}
          >
            Open app
          </Button>
        </Row>
      ) : null}
    </Stack>
  );
}

function instanceLine(instance: Instance): string {
  const live = instance.live;
  const parts = [
    stateLabel(instance.kind),
    instance.os,
    live
      ? `${formatBytes(live.memoryUsed)}${instance.memoryLimit ? ` of ${formatBytes(instance.memoryLimit)}` : ''}`
      : instance.memoryLimit
        ? `${formatBytes(instance.memoryLimit)} limit`
        : null,
    live?.rx != null ? `${formatByteRate(live.rx)} in` : null,
    instance.lan,
    instance.tailnet ? `Tailnet ${instance.tailnet}` : null,
  ];
  return parts.filter(Boolean).join(' · ');
}

function Containers({ instances, probe }: { instances: Instance[]; probe: boolean }) {
  if (instances.length === 0) return null;
  return (
    <Section title="Containers" count={instances.length}>
      <Stack gap="sm">
        {!probe ? (
          <Text as="p" variant="footnote" color="secondary">
            Live numbers need the stats probe on the NAS. Without it Server shows each container&rsquo;s limits.
          </Text>
        ) : null}
        <List>
          {instances.map((instance) => (
            <ListRow
              key={instance.name}
              leading={<Dot tone={appTone(instance.status)} label={stateLabel(instance.status)} />}
              title={instance.name}
              subtitle={instanceLine(instance)}
              trailing={
                instance.live ? (
                  <Text variant="subheadline" color="secondary" numeric>
                    {formatLoad(instance.live.cpuPercent)}
                  </Text>
                ) : (
                  <Text variant="footnote" color="secondary">
                    {instance.cpuLimit === 1 ? '1 core' : `${instance.cpuLimit} cores`}
                  </Text>
                )
              }
            />
          ))}
        </List>
      </Stack>
    </Section>
  );
}
