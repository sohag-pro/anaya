import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import { Banner, Button, Dot, List, ListRow, Map, Page, PageHeader, Section, Stack, Symbol, Text } from '@anaya/ui';
import { stateLabel, stateLine, stateTone, type VehicleSummary } from '@/domain/car';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  configured: boolean;
  monitoring: boolean;
  vehicles: VehicleSummary[];
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true };

export default function CarIndex() {
  useLive(['car']);
  const { configured, vehicles } = usePage<Props>().props;
  const [now] = useState(() => new Date());
  const [syncing, setSyncing] = useState(false);
  usePoll(30_000, { only: ['vehicles'] }, { autoStart: configured });
  const placed = vehicles.filter((vehicle) => vehicle.active && vehicle.live?.lat != null && vehicle.live?.lng != null);
  const moving = vehicles.filter((vehicle) => vehicle.live?.state === 'moving').length;
  const sync = () => {
    setSyncing(true);
    router.post('/car/sync', {}, { ...keep, onFinish: () => setSyncing(false) });
  };

  return (
    <Page width="readable">
      <Head title="Car" />
      <PageHeader
        title="Car"
        subtitle={vehicles.length ? (moving ? `${moving} moving` : 'Nothing moving') : undefined}
        actions={
          configured ? (
            <Button variant="tinted" onPress={sync} isDisabled={syncing}>
              {syncing ? 'Syncing…' : 'Sync with tracker'}
            </Button>
          ) : undefined
        }
      />
      <Stack gap="section">
        {!configured ? (
          <Banner tone="info" title="Connect your GPS tracker">
            Car reads a GPSWOX-style tracker platform. Set CAR_TRACKER_URL and either CAR_TRACKER_API_HASH or
            CAR_TRACKER_EMAIL and CAR_TRACKER_PASSWORD on the server, then restart the app. Your cars appear after the
            first sync.
          </Banner>
        ) : null}
        {placed.length > 0 ? (
          <Map
            label="Where your cars are"
            size="tall"
            markers={placed.map((vehicle) => ({
              id: String(vehicle.id),
              lat: vehicle.live!.lat!,
              lng: vehicle.live!.lng!,
              tone: stateTone[vehicle.live!.state],
              heading: vehicle.live!.state === 'moving' ? vehicle.live!.course : undefined,
              label: vehicle.name,
              detail: stateLine(vehicle.live!),
              pulse: vehicle.live!.state === 'moving',
            }))}
          />
        ) : null}
        <Section title="Cars" count={vehicles.length || undefined}>
          {vehicles.length === 0 ? (
            <Text color="secondary">
              {configured
                ? 'No cars yet. Sync with the tracker to bring them in.'
                : 'No cars yet. They come from the tracker once it is connected.'}
            </Text>
          ) : (
            <List>
              {vehicles.map((vehicle) => {
                const live = vehicle.live ?? { source: null, state: 'offline' as const };
                const fix = live.fixAt ? ` · last fix ${formatRelative(live.fixAt, now)}` : '';
                return (
                  <ListRow
                    key={vehicle.id}
                    leading={<Symbol icon="car" hue={vehicle.active ? 'orange' : 'gray'} />}
                    title={vehicle.name}
                    subtitle={`${vehicle.plate ?? 'No plate'} · ${vehicle.active ? stateLine(live) : 'Paused'}${fix}`}
                    trailing={<Dot tone={stateTone[live.state]} label={stateLabel[live.state]} />}
                    onPress={() => router.visit(`/car/${vehicle.id}`)}
                  />
                );
              })}
            </List>
          )}
        </Section>
      </Stack>
    </Page>
  );
}
