import { useState } from 'react';
import { Head, usePage } from '@inertiajs/react';
import {
  BarChart,
  Banner,
  Button,
  Card,
  Dot,
  Grid,
  LineChart,
  List,
  ListRow,
  Page,
  PageHeader,
  Section,
  Sparkline,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  Tile,
  useShell,
} from '@anaya/ui';
import {
  enduranceLine,
  eventTitle,
  formatAmps,
  formatVolts,
  formatWatts,
  outageDetail,
  seconds,
  stateDetail,
  stateTitle,
  stateTone,
  uptimeDetail,
  uptimeTone,
  uptimeValue,
  voltageTone,
  type GridOutage,
  type PowerData,
} from '@/domain/power';
import { formatDateTime, formatDuration, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  configured: boolean;
  power: PowerData;
  [key: string]: unknown;
}

const OUTAGES_SHOWN = 8;

export default function PowerIndex() {
  useLive(['power']);
  const { configured, power } = usePage<Props>().props;
  const [now] = useState(() => new Date());

  if (!configured) {
    return (
      <Page width="readable">
        <Head title="Power" />
        <PageHeader title="Power" />
        <Banner tone="info" title="Connect a smart plug to watch the grid">
          Power watches mains with a smart plug on raw grid power, outside the battery backup. Run the sidecar in
          scripts/grid-sentinel on the LAN, set the same GRID_INGEST_TOKEN on both sides, then restart the app.
        </Banner>
      </Page>
    );
  }

  return (
    <Page width="readable">
      <Head title="Power" />
      <PageHeader
        title="Power"
        subtitle={power.lastReadingAt ? `Last reading ${formatRelative(power.lastReadingAt, now)}` : undefined}
      />
      <Stack gap="section">
        <Now power={power} now={now} />
        <Trends power={power} />
        <UptimeWindows power={power} />
        <Energy power={power} />
        <Voltage power={power} now={now} />
        <Outages outages={power.outages} now={now} />
      </Stack>
    </Page>
  );
}

function Now({ power, now }: { power: PowerData; now: Date }) {
  const compact = useShell().densityComputed === 'compact';
  const { state, readouts, band } = power;
  const voltTone = voltageTone(readouts.voltage.now, band);
  const range = (lo: number | null, hi: number | null, format: (value: number | null) => string) =>
    lo !== null && hi !== null ? `24 h: ${format(lo)} to ${format(hi)}` : undefined;
  const live = state.kind === 'online';

  return (
    <Section title="Now">
      <Stack gap="sm">
        {state.kind === 'outage' ? (
          <Banner tone="critical" title={stateTitle.outage}>
            {stateDetail(state, now)}
          </Banner>
        ) : state.kind === 'offline' ? (
          <Banner tone="warning" title={stateTitle.offline}>
            {stateDetail(state, now)}
          </Banner>
        ) : null}
        <Grid min={compact ? 'sm' : 'md'}>
          <Tile
            symbol={<Symbol icon="power" hue="yellow" />}
            label="Grid"
            value={stateTitle[state.kind]}
            status={<Dot tone={stateTone[state.kind]} label={stateTitle[state.kind]} />}
            detail={state.kind === 'online' || state.kind === 'waiting' ? stateDetail(state, now) : undefined}
          />
          <Tile
            symbol={<Symbol icon="gauge" hue="orange" />}
            label="Voltage"
            value={live ? formatVolts(readouts.voltage.now) : 'No reading'}
            status={
              live && voltTone === 'critical' ? <Dot tone="critical" label="Outside the healthy band" /> : undefined
            }
            detail={range(readouts.voltage.lo, readouts.voltage.hi, formatVolts)}
          />
          <Tile
            symbol={<Symbol icon="power" hue="green" />}
            label="Load"
            value={live ? formatWatts(readouts.power.now) : 'No reading'}
            detail={
              readouts.power.hi !== null ? (
                <>
                  <Sparkline label="Load over the last 24 hours" points={values(readouts.power.series)} />{' '}
                  {`Peak ${formatWatts(readouts.power.hi)}`}
                </>
              ) : undefined
            }
          />
          <Tile
            symbol={<Symbol icon="transfer" hue="blue" />}
            label="Current"
            value={live ? formatAmps(readouts.current.now) : 'No reading'}
            detail={
              readouts.current.series.length ? (
                <>
                  <Sparkline label="Current over the last 24 hours" points={values(readouts.current.series)} />{' '}
                  {range(readouts.current.lo, readouts.current.hi, formatAmps)}
                </>
              ) : undefined
            }
          />
        </Grid>
      </Stack>
    </Section>
  );
}

const values = (series: { v: number | null }[]) => series.map((point) => point.v);

const clock = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const hourLabel = new Intl.DateTimeFormat(undefined, { hour: 'numeric' });

function Trends({ power }: { power: PowerData }) {
  const { readouts, band, ranges, hours } = power;
  const points = readouts.voltage.series.map((point) => ({ t: Date.parse(point.t), v: point.v }));
  const outages = ranges.map((range) => ({ from: Date.parse(range.from), to: Date.parse(range.to), label: 'Outage' }));
  const bars = hours.map((hour) => ({
    key: hour.at,
    value: hour.avgW === null ? null : hour.wh,
    tone: hour.outage ? ('critical' as const) : undefined,
    label: `${hourLabel.format(new Date(hour.at))}: ${
      hour.avgW === null ? 'no reading' : `${hour.wh.toFixed(0)} Wh, ${formatWatts(hour.avgW)} average`
    }${hour.outage ? ', outage' : ''}`,
  }));
  if (points.length === 0) return null;
  return (
    <Section title="Last 24 hours">
      <Stack gap="sm">
        <Card>
          <LineChart
            label="Mains voltage, last 24 hours"
            points={points}
            unit="V"
            thresholds={[
              { value: band.high, label: `High ${band.high} V` },
              { value: band.low, label: `Low ${band.low} V` },
            ]}
            ranges={outages}
            formatTime={(t) => clock.format(new Date(t))}
            formatValue={(v) => String(Math.round(v))}
            startLabel="24 hours ago"
            endLabel="Now"
          />
        </Card>
        <Card>
          <BarChart
            label="Energy by hour, last 24 hours"
            bars={bars}
            startLabel={hours[0] ? hourLabel.format(new Date(hours[0].at)) : undefined}
            endLabel="Now"
          />
        </Card>
      </Stack>
    </Section>
  );
}

function UptimeWindows({ power }: { power: PowerData }) {
  const compact = useShell().densityComputed === 'compact';
  return (
    <Section title="Uptime">
      <Grid min={compact ? 'sm' : 'md'}>
        {power.uptime.map((window) => {
          const tone = uptimeTone(window);
          return (
            <Tile
              key={window.label}
              symbol={<Symbol icon="clock" hue="yellow" />}
              label={window.label}
              value={uptimeValue(window)}
              status={tone === 'warning' || tone === 'critical' ? <Dot tone={tone} label="Below target" /> : undefined}
              detail={uptimeDetail(window)}
            />
          );
        })}
      </Grid>
    </Section>
  );
}

function Energy({ power }: { power: PowerData }) {
  const { energy, endurance } = power;
  return (
    <Section title="Energy">
      <List>
        <ListRow
          title="Last 24 hours"
          subtitle={energy.peakW !== null ? `Peak ${formatWatts(energy.peakW)}` : 'No load measured yet'}
          trailing={
            <Text variant="subheadline" color="secondary" numeric>
              {`${energy.kwh.toFixed(2)} kWh`}
            </Text>
          }
        />
        <ListRow
          title="Battery endurance"
          subtitle={
            endurance ? enduranceLine(endurance) : 'Measured when an outage outlasts the battery. None has yet.'
          }
          trailing={
            endurance ? (
              endurance.trend === 'shorter' ? (
                <StatusLabel tone="warning" label={`About ${formatDuration(endurance.averageSeconds)}`} />
              ) : (
                <Text variant="subheadline" color="secondary" numeric>
                  {`About ${formatDuration(endurance.averageSeconds)}`}
                </Text>
              )
            ) : undefined
          }
        />
      </List>
    </Section>
  );
}

function Voltage({ power, now }: { power: PowerData; now: Date }) {
  const events = power.voltageEvents;
  return (
    <Section title="Voltage events" count={events.length || undefined}>
      {events.length === 0 ? (
        <Text as="p" color="secondary">
          {`No readings outside ${power.band.low} to ${power.band.high} V.`}
        </Text>
      ) : (
        <List>
          {events.map((event) => (
            <ListRow
              key={event.id}
              leading={
                <Dot tone={event.endedAt ? 'warning' : 'critical'} label={event.endedAt ? 'Ended' : 'Ongoing'} />
              }
              title={eventTitle(event)}
              subtitle={
                event.endedAt
                  ? `${formatDateTime(event.startedAt)} · ${formatDuration(event.durationSeconds ?? 0)}`
                  : `Since ${formatDateTime(event.startedAt)} · ${formatDuration(seconds(event.startedAt, now))} so far`
              }
            />
          ))}
        </List>
      )}
    </Section>
  );
}

function outageTitle(outage: GridOutage, now: Date): string {
  const length = formatDuration(outage.durationSeconds ?? seconds(outage.startedAt, now));
  return outage.endedAt ? `Out for ${length}` : `Out for ${length} so far`;
}

function Outages({ outages, now }: { outages: GridOutage[]; now: Date }) {
  const [all, setAll] = useState(false);
  const shown = all ? outages : outages.slice(0, OUTAGES_SHOWN);
  return (
    <Section title="Outages" count={outages.length || undefined}>
      {outages.length === 0 ? (
        <Text as="p" color="secondary">
          No outages recorded.
        </Text>
      ) : (
        <Stack gap="sm">
          <List>
            {shown.map((outage) => (
              <ListRow
                key={outage.id}
                leading={
                  <Dot tone={outage.endedAt ? 'neutral' : 'critical'} label={outage.endedAt ? 'Ended' : 'Ongoing'} />
                }
                title={outageTitle(outage, now)}
                subtitle={[formatDateTime(outage.startedAt), outageDetail(outage)].filter(Boolean).join(' · ')}
              />
            ))}
          </List>
          {outages.length > OUTAGES_SHOWN ? (
            <Button variant="plain" onPress={() => setAll(!all)}>
              {all ? 'Show fewer' : `Show all ${outages.length}`}
            </Button>
          ) : null}
        </Stack>
      )}
    </Section>
  );
}
