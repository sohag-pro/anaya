import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Dot,
  Form,
  Grid,
  Link,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Symbol,
  Text,
  TextField,
  Tile,
  Timeline,
  useShell,
} from '@anaya/ui';
import {
  driveDetail,
  driveShort,
  driveTitle,
  isLive,
  offsiteTone,
  parseLog,
  runLabel,
  runLine,
  runTone,
  stepLabel,
  tiersLine,
  whereLine,
  type Archive,
  type Drive,
  type Run,
} from '@/domain/backups';
import { formatBytes } from '@/domain/server';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Totals {
  count: number;
  bytes: number;
}

interface Props {
  armed: boolean;
  drive: Drive;
  catalog: Archive[];
  runs: Run[];
  nextRun: string | null;
  lastOffsite: string | null;
  totals: { local: Totals; drive: Totals };
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true };
const ARCHIVES_SHOWN = 12;

function archiveTitle(archive: Archive): string {
  return formatDateTime(archive.at);
}

export default function BackupsIndex() {
  useLive(['backups']);
  const { armed, drive, catalog, runs, nextRun, lastOffsite, totals } = usePage<Props>().props;
  const [now] = useState(() => new Date());
  const [starting, setStarting] = useState(false);
  const [restoring, setRestoring] = useState<Archive | null>(null);
  const live = runs.some(isLive);
  usePoll(3000, { only: ['runs', 'catalog', 'totals', 'lastOffsite'] }, { autoStart: live });

  const backUp = () => {
    setStarting(true);
    router.post('/backups/run', {}, { ...keep, onFinish: () => setStarting(false) });
  };

  return (
    <Page width="readable">
      <Head title="Backups" />
      <PageHeader
        title="Backups"
        subtitle="Every hour, sealed with AES-256, on this server and Google Drive"
        actions={
          armed ? (
            <Button variant="primary" onPress={backUp} isDisabled={starting || live}>
              {live ? 'Running…' : starting ? 'Starting…' : 'Back up now'}
            </Button>
          ) : undefined
        }
      />
      <Stack gap="section">
        {!armed ? (
          <Banner tone="warning" title="Backups are off">
            No hourly backups run until the archive passphrase is set. Set BACKUP_ARCHIVE_PASSWORD on the server and
            restart the app, and keep the passphrase in your password manager: no archive opens without it.
          </Banner>
        ) : null}
        <Summary armed={armed} drive={drive} nextRun={nextRun} lastOffsite={lastOffsite} totals={totals} now={now} />
        <DriveLink drive={drive} />
        <Activity runs={runs} armed={armed} nextRun={nextRun} now={now} />
        <Archives catalog={catalog} armed={armed} onRestore={setRestoring} />
      </Stack>

      <Sheet
        isOpen={restoring !== null}
        onOpenChange={(isOpen) => !isOpen && setRestoring(null)}
        title="Restore this backup?"
      >
        {restoring ? <RestoreForm archive={restoring} onDone={() => setRestoring(null)} /> : null}
      </Sheet>
    </Page>
  );
}

function Summary({
  armed,
  drive,
  nextRun,
  lastOffsite,
  totals,
  now,
}: Pick<Props, 'armed' | 'drive' | 'nextRun' | 'lastOffsite' | 'totals'> & { now: Date }) {
  const compact = useShell().densityComputed === 'compact';
  const offsite = offsiteTone(lastOffsite, now);
  const linked = drive.status === 'online' || drive.status === 'offline';
  const count = (totals: Totals) => (totals.count === 1 ? '1 archive' : `${totals.count} archives`);
  return (
    <Grid min={compact ? 'sm' : 'md'}>
      <Tile
        symbol={<Symbol icon="cloud" hue="blue" />}
        label="Last offsite copy"
        value={lastOffsite ? formatRelative(lastOffsite, now) : linked ? 'Never' : 'Not set up'}
        status={linked && offsite === 'warning' ? <Dot tone="warning" label="Overdue" /> : undefined}
        detail={lastOffsite ? formatDateTime(lastOffsite) : undefined}
      />
      <Tile
        symbol={<Symbol icon="clock" hue="indigo" />}
        label="Next backup"
        value={armed && nextRun ? formatDateTime(nextRun) : 'Off'}
        detail={armed ? 'At the top of every hour' : 'Waiting for the passphrase'}
      />
      <Tile
        symbol={<Symbol icon="drive" hue="gray" />}
        label="On this server"
        value={count(totals.local)}
        detail={formatBytes(totals.local.bytes)}
      />
      <Tile
        symbol={<Symbol icon="backups" hue="green" />}
        label="On Google Drive"
        value={drive.status === 'online' ? count(totals.drive) : driveShort[drive.status]}
        detail={drive.status === 'online' ? formatBytes(totals.drive.bytes) : undefined}
      />
    </Grid>
  );
}

function DriveLink({ drive }: { drive: Drive }) {
  const connect = () => router.visit('/backups/drive/connect');
  const unlink = () => router.post('/backups/drive/unlink', {}, keep);
  const tone = drive.status === 'online' ? 'success' : drive.status === 'offline' ? 'critical' : 'neutral';
  return (
    <Section title="Offsite copy">
      <Stack gap="sm">
        <List>
          <ListRow
            leading={<Dot tone={tone} label={driveTitle[drive.status]} />}
            title={driveTitle[drive.status]}
            subtitle={
              drive.status === 'online' && drive.linkedAt
                ? `${driveDetail(drive)} Linked ${formatDateTime(drive.linkedAt)}.`
                : driveDetail(drive)
            }
          />
        </List>
        {drive.status !== 'unconfigured' ? (
          <Row gap="sm" wrap>
            {drive.status === 'unlinked' ? (
              <Button variant="primary" onPress={connect}>
                Link Google Drive
              </Button>
            ) : (
              <>
                <Button variant={drive.status === 'offline' ? 'primary' : 'secondary'} onPress={connect}>
                  Link again
                </Button>
                <Button variant="plain" tone="critical" onPress={unlink}>
                  Unlink
                </Button>
              </>
            )}
          </Row>
        ) : null}
      </Stack>
    </Section>
  );
}

function Activity({ runs, armed, nextRun, now }: { runs: Run[]; armed: boolean; nextRun: string | null; now: Date }) {
  const [latest, ...earlier] = runs;
  if (!latest) {
    return (
      <Section title="Activity">
        <Text as="p" color="secondary">
          {armed && nextRun
            ? `Nothing has run yet. The first backup runs at ${formatDateTime(nextRun)}, or back up now.`
            : 'Nothing has run yet.'}
        </Text>
      </Section>
    );
  }
  const live = isLive(latest);
  return (
    <Section title="Activity">
      <Stack gap="sm">
        <List>
          <ListRow
            leading={<Dot tone={runTone(latest)} label={runLabel(latest)} />}
            title={live && latest.step ? stepLabel(latest.step) : runLabel(latest)}
            subtitle={[
              runLine(latest, now),
              latest.archive,
              latest.sizeBytes !== null ? formatBytes(latest.sizeBytes) : null,
            ]
              .filter(Boolean)
              .join(' · ')}
            trailing={<StatusLabel tone={runTone(latest)} label={runLabel(latest)} />}
          />
        </List>
        {latest.log.length > 0 ? (
          <Timeline
            events={parseLog(latest.log).map((entry, index) => ({
              id: `${latest.id}-${index}`,
              title: entry.kind === 'step' ? entry.text : <Text color="secondary">{entry.text}</Text>,
              when: entry.time,
              hue: entry.kind === 'step' ? 'blue' : undefined,
            }))}
          />
        ) : null}
        {latest.stale === 'abandoned' ? (
          <Banner tone="warning">This run stopped reporting two hours ago. The next run closes it out.</Banner>
        ) : latest.stale === 'stalled' ? (
          <Banner tone="warning">This run never started. Was the app restarted? Try again.</Banner>
        ) : null}
        {latest.error && !live ? (
          <Banner tone={latest.status === 'partial' ? 'warning' : 'critical'} title="What went wrong">
            {latest.error}
          </Banner>
        ) : null}
        {earlier.length > 0 ? (
          <List>
            {earlier.map((run) => (
              <ListRow
                key={run.id}
                leading={<Dot tone={runTone(run)} label={runLabel(run)} />}
                title={`${runLabel(run)} · ${formatDateTime(run.startedAt ?? run.createdAt)}`}
                subtitle={[runLine(run, now), run.sizeBytes !== null ? formatBytes(run.sizeBytes) : null]
                  .filter(Boolean)
                  .join(' · ')}
              />
            ))}
          </List>
        ) : null}
      </Stack>
    </Section>
  );
}

function Archives({
  catalog,
  armed,
  onRestore,
}: {
  catalog: Archive[];
  armed: boolean;
  onRestore: (archive: Archive) => void;
}) {
  const [all, setAll] = useState(false);
  const shown = all ? catalog : catalog.slice(0, ARCHIVES_SHOWN);
  return (
    <Section title="Archives" count={catalog.length || undefined}>
      {catalog.length === 0 ? (
        <Text as="p" color="secondary">
          {armed ? 'No archives yet. Back up now to make the first one.' : 'No archives yet.'}
        </Text>
      ) : (
        <Stack gap="sm">
          <List>
            {shown.map((archive) => (
              <ListRow
                key={archive.name}
                title={archiveTitle(archive)}
                subtitle={`${tiersLine(archive)} · ${whereLine(archive)} · ${formatBytes(archive.size)}`}
                trailing={
                  <Row gap="sm" align="center">
                    <Link href={`/backups/download?name=${encodeURIComponent(archive.name)}`} download>
                      Download
                    </Link>
                    {armed ? (
                      <Button variant="plain" tone="critical" onPress={() => onRestore(archive)}>
                        Restore
                      </Button>
                    ) : null}
                  </Row>
                }
              />
            ))}
          </List>
          {catalog.length > ARCHIVES_SHOWN ? (
            <Button variant="plain" onPress={() => setAll(!all)}>
              {all ? 'Show fewer' : `Show all ${catalog.length}`}
            </Button>
          ) : null}
        </Stack>
      )}
    </Section>
  );
}

function RestoreForm({ archive, onDone }: { archive: Archive; onDone: () => void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [password, setPassword] = useState('');
  const [withEnv, setWithEnv] = useState(false);
  const [busy, setBusy] = useState(false);
  const submit = () => {
    setBusy(true);
    const sent = password;
    setPassword('');
    router.post(
      '/backups/restore',
      { name: archive.name, password: sent, with_env: withEnv },
      { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) },
    );
  };
  return (
    <Form
      aria-label="Restore"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <Stack gap="lg">
        <Text>
          {`${formatDateTime(archive.at)}, ${archive.local ? 'from this server' : 'from Google Drive'}. `}
          It replaces the live database and stored files. Anaya takes a snapshot of everything first and shows a holding
          page until it&rsquo;s done; you may need to sign in again.
        </Text>
        <TextField
          label="Archive passphrase"
          name="password"
          type="password"
          autoComplete="off"
          value={password}
          onChange={setPassword}
          isRequired
        />
        <Switch isSelected={withEnv} onChange={setWithEnv}>
          Also restore settings from .env
        </Switch>
        <Text variant="footnote" color="secondary">
          {withEnv
            ? 'The archived .env is merged in. The database, address and backup settings stay as they are on this server.'
            : 'This server\u2019s .env stays as it is; only data is restored.'}
        </Text>
        <Row gap="sm">
          <Button type="submit" variant="primary" tone="critical" isDisabled={busy || password === ''}>
            {busy ? 'Checking…' : 'Restore'}
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
        </Row>
      </Stack>
    </Form>
  );
}
