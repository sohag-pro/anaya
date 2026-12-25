import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Dot,
  Grid,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  Select,
  Stack,
  Switch,
  Symbol,
  Text,
  Tile,
} from '@anaya/ui';
import { formatMs, statusLabel, statusTone, type JobStatus } from '@/domain/ops';
import { formatRelative } from '@/lib/format';
import { useLive, useLiveStatus } from '@/lib/live';
import { liveDetail, liveLabel, liveTone } from '@/domain/live';

interface Job {
  id: number;
  name: string;
  queue: string;
  status: JobStatus;
  attempts: number;
  durationMs: number;
  error: string | null;
  at: string | null;
}

interface Failed {
  id: string;
  name: string;
  queue: string;
  error: string;
  failedAt: string | null;
}

interface Props {
  stats: Partial<Record<JobStatus, { count: number; averageMs: number }>>;
  jobs: Job[];
  failed: Failed[];
  filters: { status: string | null; q: string | null };
  settings: { notify_failed: boolean };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

export default function Activity() {
  useLive(['ops']);
  const live = useLiveStatus();
  const { stats, jobs, failed, filters, settings, status, error } = usePage<Props>().props;
  const [q, setQ] = useState(filters.q ?? '');
  usePoll(15_000, { only: ['stats', 'jobs', 'failed'] });
  const go = (changes: Record<string, string | undefined>) => {
    const next = { status: filters.status ?? undefined, q: filters.q ?? undefined, ...changes };
    router.get('/settings/activity', Object.fromEntries(Object.entries(next).filter(([, v]) => v)), keep);
  };
  const done = stats.succeeded;

  return (
    <Page width="readable">
      <Head title="Activity · Settings" />
      <PageHeader title="Activity" subtitle="Work Anaya ran in the background, and anything that failed." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Grid min="sm">
          <Tile
            symbol={<Symbol icon="check-circle" hue="green" />}
            label="Done today"
            value={String(done?.count ?? 0)}
            detail={done ? `Average ${formatMs(done.averageMs)}` : undefined}
          />
          <Tile
            symbol={<Symbol icon="error" hue="red" />}
            label="Failed today"
            value={String(stats.failed?.count ?? 0)}
          />
          <Tile
            symbol={<Symbol icon="clock" hue="orange" />}
            label="Retrying"
            value={String(stats.retrying?.count ?? 0)}
          />
        </Grid>

        {failed.length ? (
          <Section title="Failed for good" count={failed.length}>
            <List>
              {failed.map((job) => (
                <ListRow
                  key={job.id}
                  leading={<Dot tone="critical" label="Failed" />}
                  title={job.name}
                  subtitle={[job.error, job.failedAt ? formatRelative(job.failedAt) : null].filter(Boolean).join(' · ')}
                  trailing={
                    <Row gap="xs">
                      <Button
                        size="sm"
                        variant="tinted"
                        onPress={() => router.post(`/settings/activity/failed/${job.id}/retry`, {}, keep)}
                      >
                        Run again
                      </Button>
                      <Button
                        size="sm"
                        variant="plain"
                        onPress={() => router.delete(`/settings/activity/failed/${job.id}`, keep)}
                      >
                        Remove
                      </Button>
                    </Row>
                  }
                />
              ))}
            </List>
          </Section>
        ) : null}

        <Section title="Recent">
          <Stack gap="md">
            <Row gap="sm" wrap align="end">
              <Select
                label="Show"
                items={[
                  { id: '', label: 'Everything' },
                  ...(Object.keys(statusLabel) as JobStatus[]).map((key) => ({ id: key, label: statusLabel[key] })),
                ]}
                selectedKey={filters.status ?? ''}
                onSelectionChange={(key) => go({ status: key ? String(key) : undefined })}
              />
            </Row>
            <SearchField
              variant="inline"
              aria-label="Search jobs and errors"
              placeholder="Search jobs and errors"
              value={q}
              onChange={setQ}
              onSubmit={() => go({ q: q.trim() || undefined })}
              onClear={() => go({ q: undefined })}
            />
            {jobs.length ? (
              <List>
                {jobs.map((job) => (
                  <ListRow
                    key={job.id}
                    leading={
                      <Dot tone={statusTone[job.status] ?? 'neutral'} label={statusLabel[job.status] ?? job.status} />
                    }
                    title={job.name}
                    subtitle={[
                      statusLabel[job.status] ?? job.status,
                      job.attempts > 1 ? `${job.attempts} tries` : null,
                      formatMs(job.durationMs),
                      job.at ? formatRelative(job.at) : null,
                      job.error,
                    ]
                      .filter(Boolean)
                      .join(' · ')}
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">Nothing here yet. Jobs show up once the queue worker runs them.</Text>
            )}
          </Stack>
        </Section>

        <Section title="Alerts">
          <Switch
            isSelected={settings.notify_failed}
            onChange={(value) => router.put('/settings/ops', { notify_failed: value }, keep)}
            description="A notification when a background job fails for good."
          >
            Tell me about failures
          </Switch>
        </Section>

        <Section title="Live updates">
          <List>
            <ListRow leading={<Dot tone={liveTone[live]} />} title={liveLabel[live]} subtitle={liveDetail[live]} />
          </List>
        </Section>
      </Stack>
    </Page>
  );
}
