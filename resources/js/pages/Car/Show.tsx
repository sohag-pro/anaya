import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import { parseDate, type CalendarDate } from '@internationalized/date';
import {
  Banner,
  BarChart,
  Button,
  DateTimeField,
  Dot,
  Form,
  FormRow,
  Grid,
  Link,
  List,
  ListRow,
  Map,
  NumberField,
  Page,
  PageHeader,
  Row,
  Section,
  Select,
  Sheet,
  Stack,
  Switch,
  Symbol,
  Text,
  TextArea,
  TextField,
  Tile,
  useShell,
} from '@anaya/ui';
import {
  eventLine,
  formatDay,
  formatKm,
  formatSpeed,
  paperLine,
  parseRemind,
  remindLine,
  serviceDone,
  serviceLine,
  standingTone,
  stateLabel,
  stateLine,
  stateTone,
  weekTotals,
  type CarDetail,
  type Live,
  type Paper,
  type Service,
  type Trip,
} from '@/domain/car';
import { formatDateTime, formatDuration, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Kind {
  value: string;
  label: string;
  everyKm?: number | null;
  everyDays?: number | null;
}

interface Settings {
  monitoring: boolean;
  alert_overspeed: boolean;
  alert_geofence: boolean;
  alert_papers: boolean;
  alert_service: boolean;
  brief: boolean;
  brief_hour: number;
}

interface Props {
  configured: boolean;
  monitoring: boolean;
  settings: Settings;
  vehicles: { id: number; name: string }[];
  detail: CarDetail;
  documentKinds: Kind[];
  serviceKinds: Kind[];
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true };
const TRIPS_SHOWN = 7;

export default function CarShow() {
  useLive(['car']);
  const { configured, settings, vehicles, detail, documentKinds, serviceKinds } = usePage<Props>().props;
  const [now] = useState(() => new Date());
  const [paperSheet, setPaperSheet] = useState<Paper | 'new' | null>(null);
  const [serviceSheet, setServiceSheet] = useState(false);
  const { vehicle, live } = detail;
  // The tracker cache refreshes every half minute; so does this screen while the tracker is set up.
  usePoll(30_000, { only: ['detail'] }, { autoStart: configured && vehicle.active });
  const base = `/car/${vehicle.id}`;
  const subtitle = [vehicle.plate, vehicle.model].filter(Boolean).join(' · ') || undefined;

  return (
    <Page width="readable">
      <Head title={vehicle.name} />
      <PageHeader
        title={vehicle.name}
        subtitle={subtitle}
        actions={vehicles.length > 1 ? <Link href="/car">All cars</Link> : undefined}
      />
      <Stack gap="section">
        {!configured ? (
          <Banner tone="info" title="Connect your GPS tracker">
            Car reads a GPSWOX-style tracker platform. Set CAR_TRACKER_URL and either CAR_TRACKER_API_HASH or
            CAR_TRACKER_EMAIL and CAR_TRACKER_PASSWORD on the server, then restart the app. Papers and maintenance work
            without it.
          </Banner>
        ) : null}
        {!vehicle.active ? (
          <Banner tone="warning" title="This car is paused">
            Anaya stopped polling it and sends no alerts for it. Turn it back on under Settings.
          </Banner>
        ) : null}
        <Now name={vehicle.name} live={live} now={now} configured={configured} />
        <Driving trips={detail.trips} today={detail.today} />
        <Papers documents={detail.documents} onAdd={() => setPaperSheet('new')} onEdit={setPaperSheet} />
        <Maintenance base={base} services={detail.services} onAdd={() => setServiceSheet(true)} />
        <Events events={detail.events} />
        <CarSettings base={base} settings={settings} active={vehicle.active} configured={configured} />
      </Stack>

      <Sheet
        isOpen={paperSheet !== null}
        onOpenChange={(isOpen) => !isOpen && setPaperSheet(null)}
        title={paperSheet === 'new' ? 'Add a paper' : 'Edit paper'}
      >
        {paperSheet !== null ? (
          <PaperForm
            base={base}
            paper={paperSheet === 'new' ? null : paperSheet}
            kinds={documentKinds}
            onDone={() => setPaperSheet(null)}
          />
        ) : null}
      </Sheet>
      <Sheet isOpen={serviceSheet} onOpenChange={setServiceSheet} title="Log a service">
        {serviceSheet ? (
          <ServiceForm
            base={base}
            kinds={serviceKinds}
            odometer={live.odometerKm ?? null}
            today={detail.today}
            onDone={() => setServiceSheet(false)}
          />
        ) : null}
      </Sheet>
    </Page>
  );
}

function onOff(value: boolean | null | undefined, on = 'On', off = 'Off'): string {
  if (value === null || value === undefined) return 'No reading';
  return value ? on : off;
}

function Now({ name, live, now, configured }: { name: string; live: Live; now: Date; configured: boolean }) {
  const compact = useShell().densityComputed === 'compact';
  const fix = live.fixAt ? `Last fix ${formatRelative(live.fixAt, now)}` : undefined;
  return (
    <Section title="Now">
      <Stack gap="sm">
        {configured && live.source === 'banked' ? (
          <Banner tone="warning" title="The tracker isn't answering">
            {`This is the last position Anaya saved${live.fixAt ? `, ${formatRelative(live.fixAt, now)}` : ''}.`}
          </Banner>
        ) : null}
        {live.lat != null && live.lng != null ? (
          <Map
            label={`Where ${name} is`}
            markers={[
              {
                id: 'car',
                lat: live.lat,
                lng: live.lng,
                tone: stateTone[live.state],
                heading: live.state === 'moving' ? live.course : undefined,
                label: name,
                detail: stateLine(live),
                pulse: live.state === 'moving',
              },
            ]}
            trail={(live.tail ?? []).map(([lat, lng]) => ({ lat, lng }))}
          />
        ) : null}
        <Grid min={compact ? 'sm' : 'md'}>
          <Tile
            symbol={<Symbol icon="car" hue="orange" />}
            label="State"
            value={stateLabel[live.state]}
            status={<Dot tone={stateTone[live.state]} label={stateLabel[live.state]} />}
            detail={live.source ? (live.state === 'offline' ? fix : stateLine(live)) : 'No fix yet'}
          />
          <Tile
            symbol={<Symbol icon="gauge" hue="blue" />}
            label="Speed"
            value={live.source && live.state !== 'offline' ? formatSpeed(live.speed ?? 0) : 'No reading'}
            detail={
              live.source && live.state !== 'offline' ? `Ignition ${onOff(live.ignition).toLowerCase()}` : undefined
            }
          />
          <Tile
            symbol={<Symbol icon="transfer" hue="teal" />}
            label="Odometer"
            value={formatKm(live.odometerKm)}
            detail={live.source === 'live' ? fix : undefined}
          />
          <Tile
            symbol={<Symbol icon="power" hue="green" />}
            label="Battery"
            value={live.battery !== null && live.battery !== undefined ? `${live.battery}%` : 'No reading'}
            detail={live.charging === true ? 'Charging' : live.charging === false ? 'Not charging' : undefined}
          />
        </Grid>
        {live.source === 'live' ? (
          <Text variant="footnote" color="secondary">
            {[
              live.satellites !== null && live.satellites !== undefined ? `${live.satellites} satellites` : null,
              live.gsm !== null && live.gsm !== undefined ? `Signal ${live.gsm}` : null,
              live.engineLocked ? 'Engine locked' : null,
            ]
              .filter(Boolean)
              .join(' · ')}
          </Text>
        ) : null}
      </Stack>
    </Section>
  );
}

function Driving({ trips, today }: { trips: Trip[]; today: string }) {
  const compact = useShell().densityComputed === 'compact';
  const week = weekTotals(trips, today);
  const ordered = [...trips].reverse();
  return (
    <Section title="Driving">
      {trips.length === 0 ? (
        <Text color="secondary">No trips yet. Anaya sums up each day of driving overnight.</Text>
      ) : (
        <Stack gap="md">
          <Grid min={compact ? 'sm' : 'md'}>
            <Tile
              symbol={<Symbol icon="car" hue="orange" />}
              label="Last 7 days"
              value={formatKm(week.distanceKm)}
              detail={week.days === 1 ? 'Driven on 1 day' : `Driven on ${week.days} days`}
            />
            <Tile
              symbol={<Symbol icon="gauge" hue="red" />}
              label="Top speed this week"
              value={week.topSpeed ? formatSpeed(week.topSpeed) : 'No reading'}
            />
          </Grid>
          {ordered.length > 1 ? (
            <BarChart
              label="Distance driven each day"
              bars={ordered.map((trip) => ({
                key: trip.day,
                value: trip.distanceKm,
                label: `${formatDay(trip.day)}: ${formatKm(trip.distanceKm)}`,
              }))}
              startLabel={formatDay(ordered[0]!.day)}
              endLabel={formatDay(ordered[ordered.length - 1]!.day)}
            />
          ) : null}
          <List>
            {trips.slice(0, TRIPS_SHOWN).map((trip) => (
              <ListRow
                key={trip.day}
                title={formatDay(trip.day)}
                subtitle={
                  trip.distanceKm > 0
                    ? `Driving ${formatDuration(trip.movingSeconds)} · idle ${formatDuration(trip.idleSeconds)} · top ${formatSpeed(trip.topSpeed)}`
                    : 'Parked all day'
                }
                trailing={<Text>{formatKm(trip.distanceKm)}</Text>}
              />
            ))}
          </List>
        </Stack>
      )}
    </Section>
  );
}

function Papers({
  documents,
  onAdd,
  onEdit,
}: {
  documents: Paper[];
  onAdd: () => void;
  onEdit: (paper: Paper) => void;
}) {
  return (
    <Section title="Papers" count={documents.length || undefined}>
      <Stack gap="md">
        {documents.length === 0 ? (
          <Text color="secondary">
            No papers yet. Add the tax token, insurance and fitness certificate, and Anaya reminds you before each
            expires.
          </Text>
        ) : (
          <List>
            {documents.map((paper) => (
              <ListRow
                key={paper.id}
                leading={<Dot tone={standingTone[paper.standing]} label={paperLine(paper)} />}
                title={paper.label}
                subtitle={`${paperLine(paper)} · ${formatDay(paper.expiresOn)}${paper.automatic ? ' · from the tracker' : ''}`}
                onPress={() => onEdit(paper)}
              />
            ))}
          </List>
        )}
        <Row>
          <Button variant="tinted" onPress={onAdd}>
            Add a paper
          </Button>
        </Row>
      </Stack>
    </Section>
  );
}

function Maintenance({ base, services, onAdd }: { base: string; services: Service[]; onAdd: () => void }) {
  const remove = (service: Service) => router.delete(`${base}/services/${service.id}`, keep);
  return (
    <Section title="Maintenance" count={services.length || undefined}>
      <Stack gap="md">
        {services.length === 0 ? (
          <Text color="secondary">
            No services logged. Log an oil change or a brake service and Anaya works out when the next one is due.
          </Text>
        ) : (
          <List>
            {services.map((service) => (
              <ListRow
                key={service.id}
                leading={<Dot tone={standingTone[service.standing]} label={serviceLine(service)} />}
                title={service.kindLabel}
                subtitle={`${serviceLine(service)} · ${serviceDone(service)}${service.notes ? ` · ${service.notes}` : ''}`}
                trailing={
                  <Button size="sm" variant="plain" tone="critical" onPress={() => remove(service)}>
                    Remove
                  </Button>
                }
              />
            ))}
          </List>
        )}
        <Row>
          <Button variant="tinted" onPress={onAdd}>
            Log a service
          </Button>
        </Row>
      </Stack>
    </Section>
  );
}

function Events({ events }: { events: CarDetail['events'] }) {
  if (events.length === 0) return null;
  return (
    <Section title="Recent alerts">
      <List>
        {events.map((event) => (
          <ListRow
            key={event.id}
            leading={<Dot tone={event.kind === 'overspeed' ? 'warning' : 'info'} label={event.label} />}
            title={eventLine(event)}
            subtitle={formatDateTime(event.at)}
          />
        ))}
      </List>
    </Section>
  );
}

const hours = Array.from({ length: 24 }, (_, hour) => ({
  id: String(hour),
  label: new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).format(new Date(2026, 0, 1, hour)),
}));

function CarSettings({
  base,
  settings,
  active,
  configured,
}: {
  base: string;
  settings: Settings;
  active: boolean;
  configured: boolean;
}) {
  const [syncing, setSyncing] = useState(false);
  const save = (values: Partial<Settings>) => router.put('/settings/car', values, keep);
  const sync = () => {
    setSyncing(true);
    router.post('/car/sync', {}, { ...keep, onFinish: () => setSyncing(false) });
  };
  return (
    <Section title="Settings">
      <Form aria-label="Car settings">
        <Stack gap="md">
          <Switch isSelected={active} onChange={() => router.post(`${base}/active`, {}, keep)}>
            Track this car
          </Switch>
          <Switch
            isSelected={settings.monitoring}
            onChange={(value) => save({ monitoring: value })}
            description="Save a position every three minutes and alert on tracker events."
          >
            Watch the tracker
          </Switch>
          <Switch isSelected={settings.alert_overspeed} onChange={(value) => save({ alert_overspeed: value })}>
            Alert when speeding
          </Switch>
          <Switch isSelected={settings.alert_geofence} onChange={(value) => save({ alert_geofence: value })}>
            Alert on geofence crossings
          </Switch>
          <Switch isSelected={settings.alert_papers} onChange={(value) => save({ alert_papers: value })}>
            Remind before papers expire
          </Switch>
          <Switch isSelected={settings.alert_service} onChange={(value) => save({ alert_service: value })}>
            Remind when a service is due
          </Switch>
          <Switch
            isSelected={settings.brief}
            onChange={(value) => save({ brief: value })}
            description="Yesterday's driving and papers coming up, once a day."
          >
            Morning brief
          </Switch>
          {settings.brief ? (
            <Select
              label="Brief time"
              items={hours}
              selectedKey={String(settings.brief_hour)}
              onSelectionChange={(key) => key !== null && save({ brief_hour: Number(key) })}
            />
          ) : null}
          {configured ? (
            <Row gap="sm" align="center" wrap>
              <Button variant="tinted" onPress={sync} isDisabled={syncing}>
                {syncing ? 'Syncing…' : 'Sync with tracker'}
              </Button>
              <Text variant="footnote" color="secondary">
                Names and plates come from the tracker each night.
              </Text>
            </Row>
          ) : null}
        </Stack>
      </Form>
    </Section>
  );
}

function PaperForm({
  base,
  paper,
  kinds,
  onDone,
}: {
  base: string;
  paper: Paper | null;
  kinds: Kind[];
  onDone: () => void;
}) {
  const errors = usePage<Props>().props.errors ?? {};
  const automatic = paper?.automatic ?? false;
  const [kind, setKind] = useState(paper?.kind ?? 'tax_token');
  const [label, setLabel] = useState(paper?.label ?? kinds.find((k) => k.value === 'tax_token')?.label ?? '');
  const [issued, setIssued] = useState<CalendarDate | null>(paper?.issuedOn ? parseDate(paper.issuedOn) : null);
  const [expires, setExpires] = useState<CalendarDate | null>(paper ? parseDate(paper.expiresOn) : null);
  const [remind, setRemind] = useState(paper ? paper.remindDays.join(', ') : '30, 15, 7, 1');
  const [busy, setBusy] = useState(false);
  const items = automatic
    ? [{ id: 'device_sim', label: 'Tracker SIM' }]
    : kinds.map((k) => ({ id: k.value, label: k.label }));
  const options = { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) };

  const submit = () => {
    setBusy(true);
    const data = {
      kind,
      label,
      issued_on: issued?.toString() ?? null,
      expires_on: expires?.toString() ?? null,
      remind_days: remind,
    };
    if (paper) router.put(`${base}/documents/${paper.id}`, data, options);
    else router.post(`${base}/documents`, data, options);
  };
  const remove = () => {
    if (!paper) return;
    setBusy(true);
    router.delete(`${base}/documents/${paper.id}`, options);
  };

  return (
    <Form
      aria-label={paper ? 'Edit paper' : 'Add a paper'}
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <Select
            label="Kind"
            name="kind"
            items={items}
            selectedKey={kind}
            isDisabled={automatic}
            onSelectionChange={(key) => {
              if (!key) return;
              const next = String(key);
              const previous = kinds.find((k) => k.value === kind)?.label;
              setKind(next);
              // Suggest a name until the owner types one.
              if (label === '' || label === previous) setLabel(kinds.find((k) => k.value === next)?.label ?? '');
            }}
          />
        </FormRow>
        <FormRow>
          <TextField label="Name" name="label" value={label} onChange={setLabel} isRequired maxLength={120} />
        </FormRow>
        <FormRow>
          <DateTimeField
            label="Issued"
            name="issued_on"
            granularity="day"
            value={issued}
            onChange={setIssued}
            description="Optional."
          />
        </FormRow>
        <FormRow>
          <DateTimeField
            label="Expires"
            name="expires_on"
            granularity="day"
            value={expires}
            onChange={setExpires}
            isRequired
            isDisabled={automatic}
            description={automatic ? 'The tracker keeps this date current.' : undefined}
          />
        </FormRow>
        <FormRow>
          <TextField
            label="Remind days before"
            name="remind_days"
            value={remind}
            onChange={setRemind}
            maxLength={60}
            description={remindLine(parseRemind(remind))}
          />
        </FormRow>
        <Row gap="sm" wrap>
          <Button type="submit" variant="primary" isDisabled={busy || label.trim() === '' || expires === null}>
            {paper ? 'Save' : 'Add'}
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
          {paper && !automatic ? (
            <Button variant="plain" tone="critical" onPress={remove} isDisabled={busy}>
              Remove
            </Button>
          ) : null}
        </Row>
      </Stack>
    </Form>
  );
}

function ServiceForm({
  base,
  kinds,
  odometer,
  today,
  onDone,
}: {
  base: string;
  kinds: Kind[];
  odometer: number | null;
  today: string;
  onDone: () => void;
}) {
  const errors = usePage<Props>().props.errors ?? {};
  const [kind, setKind] = useState('engine_oil');
  const [performed, setPerformed] = useState<CalendarDate | null>(parseDate(today));
  const [km, setKm] = useState<number>(odometer !== null ? Math.round(odometer) : Number.NaN);
  const [notes, setNotes] = useState('');
  const [busy, setBusy] = useState(false);
  const chosen = kinds.find((k) => k.value === kind);
  const next =
    chosen?.everyKm && chosen.everyDays
      ? `The next one is due in ${formatKm(chosen.everyKm)} or ${chosen.everyDays} days, whichever comes first.`
      : 'No schedule for this kind.';

  const submit = () => {
    setBusy(true);
    router.post(
      `${base}/services`,
      {
        kind,
        performed_on: performed?.toString() ?? null,
        odometer_km: Number.isNaN(km) ? null : km,
        notes,
      },
      { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) },
    );
  };

  return (
    <Form
      aria-label="Log a service"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <Select
            label="What was done"
            name="kind"
            items={kinds.map((k) => ({ id: k.value, label: k.label }))}
            selectedKey={kind}
            onSelectionChange={(key) => key && setKind(String(key))}
            description={next}
          />
        </FormRow>
        <FormRow>
          <DateTimeField
            label="Done on"
            name="performed_on"
            granularity="day"
            value={performed}
            onChange={setPerformed}
            isRequired
          />
        </FormRow>
        <FormRow>
          <NumberField
            label="Odometer (km)"
            name="odometer_km"
            value={km}
            onChange={setKm}
            minValue={0}
            description={
              odometer !== null ? 'Filled from the tracker. Change it if the service was earlier.' : undefined
            }
          />
        </FormRow>
        <FormRow>
          <TextArea label="Notes" name="notes" value={notes} onChange={setNotes} maxLength={2000} />
        </FormRow>
        <Row gap="sm">
          <Button type="submit" variant="primary" isDisabled={busy || performed === null}>
            Log
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
        </Row>
      </Stack>
    </Form>
  );
}
