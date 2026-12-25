import { useMemo, useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Text,
  TextArea,
  TextField,
} from '@anaya/ui';
import { formatRelative } from '@/lib/format';

interface Feed {
  id: number;
  name: string;
  timezone: string;
  status: 'ok' | 'unchanged' | 'error' | null;
  error: string | null;
  eventCount: number;
  lastSyncedAt: string | null;
}

interface Values {
  track_phrases: string;
  ignore_phrases: string;
  digest: boolean;
  digest_hour: number;
}

interface Props {
  feeds: Feed[];
  values: Values;
  timezone: string;
  status: string | null;
  errors: Partial<Record<keyof Values, string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

const hours = Array.from({ length: 24 }, (_, hour) => ({
  id: String(hour),
  label: `${String(hour).padStart(2, '0')}:00`,
}));

function feedLine(feed: Feed): string {
  const events = feed.eventCount === 1 ? '1 event' : `${feed.eventCount} events`;
  if (!feed.lastSyncedAt) return 'Not synced yet';
  return `${events} · Synced ${formatRelative(feed.lastSyncedAt)}`;
}

export default function Deadlines() {
  const { feeds, values, timezone, status, errors } = usePage<Props>().props;
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Feed | null>(null);
  const [syncing, setSyncing] = useState<number | null>(null);

  const sync = (feed: Feed) => {
    setSyncing(feed.id);
    router.post(`/settings/deadlines/feeds/${feed.id}/sync`, {}, { ...keep, onFinish: () => setSyncing(null) });
  };

  const save = (data: Partial<Values>) => router.put('/settings/deadlines', data, keep);

  return (
    <Page width="readable">
      <Head title="Deadlines" />
      <PageHeader
        title="Deadlines"
        subtitle="Subscribe to a course or school calendar. Its deadlines show in Tasks, with reminders before each one."
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}

        <Section title="Calendar feeds" count={feeds.length || undefined}>
          <Stack gap="md">
            {feeds.length > 0 ? (
              <List>
                {feeds.map((feed) => (
                  <ListRow
                    key={feed.id}
                    title={feed.name}
                    subtitle={
                      feed.status === 'error' ? (
                        <StatusLabel tone="critical" label={feed.error ?? 'The last sync failed.'} />
                      ) : syncing === feed.id ? (
                        'Syncing…'
                      ) : (
                        feedLine(feed)
                      )
                    }
                    trailing={
                      <MenuTrigger>
                        <Button variant="plain" icon="ellipsis" label={`Actions for ${feed.name}`} />
                        <Menu>
                          <MenuItem id="sync" label="Sync now" onAction={() => sync(feed)} />
                          <MenuItem id="remove" label="Remove" destructive onAction={() => setRemoving(feed)} />
                        </Menu>
                      </MenuTrigger>
                    }
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">
                No feeds yet. Copy the private subscription address from your course or school calendar.
              </Text>
            )}
            <Stack gap="xs">
              <Button variant={feeds.length ? 'tinted' : 'primary'} icon="plus" onPress={() => setAdding(true)}>
                Add feed
              </Button>
              <Text variant="footnote" color="secondary">
                Feeds sync every 6 hours. The address is stored encrypted and never shown again.
              </Text>
            </Stack>
          </Stack>
        </Section>

        <Phrases values={values} errors={errors} />

        <Form aria-label="Morning list" validationErrors={errors}>
          <FormSection
            title="Morning list"
            footer={`A notification with the deadlines due in the next 7 days, sent at this hour in ${timezone.replaceAll('_', ' ')}.`}
          >
            <FormRow>
              <Switch isSelected={values.digest} onChange={(digest) => save({ digest })}>
                Send the week ahead each morning
              </Switch>
            </FormRow>
            {values.digest ? (
              <FormRow>
                <Select
                  label="Time"
                  name="digest_hour"
                  items={hours}
                  selectedKey={String(values.digest_hour)}
                  errorMessage={errors.digest_hour}
                  onSelectionChange={(key) => key && save({ digest_hour: Number(key) })}
                />
              </FormRow>
            ) : null}
          </FormSection>
        </Form>
      </Stack>

      <AddFeedSheet
        key={adding ? 'open' : 'closed'}
        isOpen={adding}
        timezone={timezone}
        onClose={() => setAdding(false)}
      />
      <Sheet
        isOpen={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={removing ? `Remove ${removing.name}?` : 'Remove feed'}
      >
        <Stack gap="lg">
          <Text>Its events and their reminders go too. Adding the feed again brings them back.</Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setRemoving(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() => {
                if (!removing) return;
                router.delete(`/settings/deadlines/feeds/${removing.id}`, {
                  ...keep,
                  onFinish: () => setRemoving(null),
                });
              }}
            >
              Remove feed
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}

function Phrases({ values, errors }: { values: Values; errors: Props['errors'] }) {
  const [track, setTrack] = useState(values.track_phrases);
  const [ignore, setIgnore] = useState(values.ignore_phrases);
  const [saving, setSaving] = useState(false);
  const changed = track !== values.track_phrases || ignore !== values.ignore_phrases;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    router.put(
      '/settings/deadlines',
      { track_phrases: track, ignore_phrases: ignore },
      { ...keep, onFinish: () => setSaving(false) },
    );
  };

  return (
    <Form aria-label="Which events count" onSubmit={submit} validationErrors={errors}>
      <FormSection
        title="Which events count"
        footer='One phrase per line, matched as whole words. A title ending in "- due" always counts. You can also track or ignore single events in Tasks.'
      >
        <FormRow>
          <TextArea
            label="Track events with"
            name="track_phrases"
            rows={9}
            value={track}
            errorMessage={errors.track_phrases}
            onChange={setTrack}
          />
        </FormRow>
        <FormRow>
          <TextArea
            label="Ignore events with"
            name="ignore_phrases"
            rows={6}
            value={ignore}
            errorMessage={errors.ignore_phrases}
            onChange={setIgnore}
          />
        </FormRow>
        <FormRow variant="actions">
          <Button variant="primary" type="submit" isDisabled={!changed} isPending={saving}>
            Save phrases
          </Button>
        </FormRow>
      </FormSection>
    </Form>
  );
}

interface FeedData {
  name: string;
  url: string;
  timezone: string;
}

function AddFeedSheet({ isOpen, timezone, onClose }: { isOpen: boolean; timezone: string; onClose(): void }) {
  const form = useForm<FeedData>({ name: '', url: '', timezone });
  const zones = useMemo(() => {
    const names = Intl.supportedValuesOf('timeZone');
    const all = names.includes(timezone) ? names : [timezone, ...names];
    return all.map((zone) => ({ id: zone, label: zone.replaceAll('_', ' ') }));
  }, [timezone]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/settings/deadlines/feeds', { ...keep, onSuccess: onClose });
  };

  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title="Add feed">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Add feed">
        <Stack gap="lg">
          <FormSection>
            <FormRow>
              <TextField
                label="Name"
                name="name"
                isRequired
                autoFocus
                placeholder="Coursework"
                value={form.data.name}
                errorMessage={form.errors.name}
                onChange={(value) => {
                  form.setData('name', value);
                  form.clearErrors('name');
                }}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="Calendar address"
                name="url"
                type="url"
                isRequired
                description="The private .ics or webcal:// link from the calendar's subscribe or export option."
                placeholder="https://calendar.example.edu/feed.ics"
                value={form.data.url}
                errorMessage={form.errors.url}
                onChange={(value) => {
                  form.setData('url', value);
                  form.clearErrors('url');
                }}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Calendar timezone"
                name="timezone"
                description="Used for all-day deadlines, which are due at the end of their day here."
                items={zones}
                selectedKey={form.data.timezone}
                errorMessage={form.errors.timezone}
                onSelectionChange={(key) => key && form.setData('timezone', key)}
              />
            </FormRow>
          </FormSection>
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              Add and sync
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}
