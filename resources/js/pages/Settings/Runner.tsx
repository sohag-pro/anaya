import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Grid,
  List,
  ListRow,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Stack,
  StatusLabel,
  Switch,
  Symbol,
  Text,
  Tile,
} from '@anaya/ui';
import {
  containerLabel,
  containerTone,
  envTone,
  groupContainers,
  hostState,
  orphanLabel,
  reapLine,
  type ContainerRow,
  type Environment,
  type ReapSummary,
  type Run,
  type Setup,
  type Snapshot,
} from '@/domain/runner';
import { formatBytes } from '@/domain/server';
import { formatPercent, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { EnvironmentActions, RunRow, environmentSubtitle } from '@/patterns/RunnerParts';

interface Props {
  setup: Setup;
  telemetry: Snapshot | null;
  environments: Environment[];
  runs: Run[];
  lastReap: ReapSummary | null;
  settings: { alerts: boolean };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

function ContainerItem({ row }: { row: ContainerRow }) {
  const usage = [
    row.cpu !== null ? `CPU ${formatPercent(row.cpu, 1)}` : null,
    row.mem !== null ? formatBytes(row.mem) : null,
  ].filter(Boolean);
  return (
    <ListRow
      leading={
        <StatusLabel tone={containerTone(row)} label={row.orphan ? orphanLabel[row.orphan] : containerLabel(row)} />
      }
      title={row.name}
      subtitle={[row.project, row.service, row.image, ...usage].filter(Boolean).join(' · ')}
      trailing={
        row.orphan ? (
          <Button
            size="sm"
            variant="tinted"
            tone="critical"
            onPress={() => router.post(`/settings/runner/orphans/${encodeURIComponent(row.id)}`, {}, keep)}
          >
            Remove
          </Button>
        ) : undefined
      }
    />
  );
}

export default function RunnerSettings() {
  const { setup, telemetry, environments, runs, lastReap, settings, status, error } = usePage<Props>().props;
  useLive(['runner']);
  usePoll(20_000, { only: ['telemetry', 'environments', 'runs', 'lastReap'] }, { autoStart: setup.enabled });
  const host = hostState(setup, telemetry);
  const health = telemetry?.health;
  const usable = setup.enabled && setup.configured;
  const orphans = telemetry?.containers.filter((row) => row.orphan) ?? [];

  return (
    <Page width="readable">
      <Head title="Runner · Settings" />
      <PageHeader
        title="Runner"
        subtitle="The separate host that builds and runs repository code in containers."
        actions={
          usable ? (
            <Row controls>
              <Button variant="plain" icon="refresh" onPress={() => router.post('/settings/runner/probe', {}, keep)}>
                Check now
              </Button>
              <Button variant="tinted" onPress={() => router.post('/settings/runner/reap', {}, keep)}>
                Reap now
              </Button>
            </Row>
          ) : undefined
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {!setup.enabled ? (
          <Banner tone="info" title="The runner is off">
            Builds and commands are refused and nothing is sent to a host. Set RUNNER_ENABLED, RUNNER_HOST and
            RUNNER_KEY on the server to turn it on.
          </Banner>
        ) : !setup.configured ? (
          <Banner tone="warning" title="The runner isn't set up">
            {`Set ${setup.missing.join(' and ')} on the server.`}
          </Banner>
        ) : health && !health.reachable ? (
          <Banner tone="critical" title="The runner is offline">
            {health.error ?? 'It does not answer over SSH.'} Builds and commands wait until it is back.
          </Banner>
        ) : null}

        <Section title="Host">
          <Stack gap="md">
            <List>
              <ListRow
                leading={<StatusLabel tone={host.tone} label={host.label} />}
                title={setup.host ? `${setup.user}@${setup.host}` : 'No host set'}
                subtitle={[
                  health?.podman_version ? `Podman ${health.podman_version}` : null,
                  `Up to ${setup.maxRunning} environments at once`,
                  telemetry ? `Checked ${formatRelative(telemetry.at)}` : null,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              />
            </List>
            {health?.reachable ? (
              <Grid min="sm">
                <Tile
                  symbol={<Symbol icon="cpu" hue="blue" />}
                  label="CPU"
                  value={health.cpu_pct !== null ? formatPercent(health.cpu_pct, 0) : 'Unknown'}
                  detail={`${health.running} containers running`}
                />
                <Tile
                  symbol={<Symbol icon="memory" hue="purple" />}
                  label="Memory"
                  value={health.mem_used !== null ? formatBytes(health.mem_used) : 'Unknown'}
                  detail={health.mem_total !== null ? `of ${formatBytes(health.mem_total)}` : undefined}
                />
                <Tile
                  symbol={<Symbol icon="drive" hue="orange" />}
                  label="Workspace disk"
                  value={telemetry?.disk ? formatPercent(telemetry.disk.pct, 0) : 'Unknown'}
                  detail={
                    telemetry?.disk
                      ? `${formatBytes(telemetry.disk.used)} of ${formatBytes(telemetry.disk.total)}`
                      : undefined
                  }
                />
              </Grid>
            ) : null}
          </Stack>
        </Section>

        <Section title="Environments" count={environments.length}>
          {environments.length ? (
            <List>
              {environments.map((env) => (
                <ListRow
                  key={env.id}
                  leading={<StatusLabel tone={envTone[env.state]} label={env.stateLabel} />}
                  title={env.repository ?? env.project}
                  subtitle={env.lastError ?? environmentSubtitle(env)}
                  trailing={
                    usable ? (
                      <EnvironmentActions
                        env={env}
                        onAction={(action) => router.post(`/runner/environments/${env.id}/${action}`, {}, keep)}
                      />
                    ) : undefined
                  }
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">No environments yet. Build one from a repository's page.</Text>
          )}
        </Section>

        <Section title="Containers" count={telemetry?.containers.length}>
          <Stack gap="md">
            {orphans.length ? (
              <Banner tone="warning">
                {`${orphans.length} ${orphans.length === 1 ? 'container has' : 'containers have'} no owner. The reaper removes them on its next run, or remove them now.`}
              </Banner>
            ) : null}
            {telemetry?.error ? <Banner tone="warning">{telemetry.error}</Banner> : null}
            {telemetry?.containers.length ? (
              <List>
                {groupContainers(telemetry.containers)
                  .flatMap((group) => group.rows)
                  .map((row) => (
                    <ContainerItem key={row.id} row={row} />
                  ))}
              </List>
            ) : (
              <Text color="secondary">{telemetry ? 'No containers on the runner.' : 'No reading yet.'}</Text>
            )}
          </Stack>
        </Section>

        <Section title="Recent runs" count={runs.length}>
          {runs.length ? (
            <List>
              {runs.map((run) => (
                <RunRow key={run.id} run={run} showRepository />
              ))}
            </List>
          ) : (
            <Text color="secondary">No commands have run yet.</Text>
          )}
        </Section>

        <Section title="Reaper">
          <Stack gap="md">
            <Text color="secondary">
              Every ten minutes it stops environments idle for {setup.idleStopMinutes} minutes, tears down those of
              repositories that are off, removes orphan containers and stale images, and watches the disk.
            </Text>
            {lastReap?.at ? (
              <List>
                <ListRow
                  leading={
                    <StatusLabel
                      tone={lastReap.errors.length ? 'warning' : 'success'}
                      label={formatRelative(lastReap.at)}
                    />
                  }
                  title={reapLine(lastReap)}
                  subtitle={lastReap.errors.length ? lastReap.errors.join(' · ') : undefined}
                />
              </List>
            ) : (
              <Text color="secondary">It hasn't run yet.</Text>
            )}
            {lastReap?.errors.length ? <Prose mono>{lastReap.errors.join('\n')}</Prose> : null}
            <Switch
              isSelected={settings.alerts}
              onChange={(value) => router.put('/settings/runner', { alerts: value }, keep)}
              description="A notification when the runner is down for a while, its disk fills up or a build fails."
            >
              Tell me about runner problems
            </Switch>
          </Stack>
        </Section>
      </Stack>
    </Page>
  );
}
