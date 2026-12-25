import { useEffect, useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Dot,
  Form,
  FormRow,
  Link,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  Select,
  Sheet,
  Stack,
  Text,
  TextField,
} from '@anaya/ui';
import {
  addressText,
  cadenceLabel,
  cadenceLine,
  cadenceTone,
  channelLabel,
  dateLabel,
  dateLine,
  roleLine,
  type Cadence,
  type Details,
  type Group,
  type PersonValue,
  type RelationshipKind,
} from '@/domain/people';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Edge {
  id: number;
  label: string;
  personId: number;
  name: string;
}

interface Event {
  id: number;
  kind: 'manual' | 'task' | 'assistant';
  at: string;
  summary: string | null;
}

interface Props {
  person: PersonValue;
  relationship: string | null;
  cadence: Cadence | null;
  details: Details;
  edges: Edge[];
  timeline: Event[];
  groups: Group[];
  types: RelationshipKind[];
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true };

const eventKind: Record<Event['kind'], string> = {
  manual: 'Logged by you',
  task: 'Check-in task done',
  assistant: 'Logged by the assistant',
};

export default function PeopleShow() {
  useLive(['people']);
  const { person, relationship, cadence, details, edges, timeline, groups, types, status, error } =
    usePage<Props>().props;
  const [now] = useState(() => new Date());
  const [logging, setLogging] = useState(false);
  const [linking, setLinking] = useState(false);
  const [trashing, setTrashing] = useState(false);
  const base = `/people/${person.id}`;
  const role = roleLine(person.jobTitle, person.organization);
  const subtitle = [role, relationship, person.nickname ? `“${person.nickname}”` : null].filter(Boolean).join(' · ');
  const groupNames = groups.filter((group) => details.groups.includes(group.id)).map((group) => group.name);
  const links = details.channels.filter((channel) => channel.href);

  return (
    <Page width="readable">
      <Head title={person.displayName} />
      <PageHeader
        title={person.vip ? `${person.displayName} · VIP` : person.displayName}
        subtitle={subtitle || undefined}
        actions={
          <Row gap="sm">
            <Button variant="tinted" onPress={() => router.visit(`${base}/edit`)}>
              Edit
            </Button>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${person.displayName}`} />
              <Menu>
                <MenuItem
                  id="vip"
                  label={person.vip ? 'Remove from VIP' : 'Mark as VIP'}
                  onAction={() => router.post(`${base}/vip`, {}, keep)}
                />
                <MenuItem id="trash" label="Move to trash" destructive onAction={() => setTrashing(true)} />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {links.length ? (
          <Row gap="sm" wrap>
            {links.map((channel) => (
              <Button
                key={channel.id}
                variant="secondary"
                size="sm"
                onPress={() =>
                  window.open(channel.href!, channel.href!.startsWith('http') ? '_blank' : '_self', 'noopener')
                }
              >
                {channel.kind === 'phone' ? 'Call' : (channelLabel[channel.kind] ?? 'Open')}
              </Button>
            ))}
          </Row>
        ) : null}

        <Section title="Keeping in touch">
          <Stack gap="md">
            <List>
              <ListRow
                leading={
                  cadence ? <Dot tone={cadenceTone[cadence.state]} label={cadenceLabel[cadence.state]} /> : undefined
                }
                title={cadence ? cadenceLabel[cadence.state] : 'No check-in rhythm'}
                subtitle={cadence ? cadenceLine(cadence, now) : 'Edit to choose how often to check in.'}
              />
              <ListRow
                title="Last contact"
                subtitle={person.lastContactAt ? formatRelative(person.lastContactAt, now) : 'Never logged'}
              />
            </List>
            <Row>
              <Button variant="primary" onPress={() => setLogging(true)}>
                Log contact
              </Button>
            </Row>
          </Stack>
        </Section>

        {details.dates.length ? (
          <Section title="Dates">
            <List>
              {details.dates.map((date) => (
                <ListRow
                  key={date.id}
                  title={date.kind === 'custom' && date.title ? date.title : (dateLabel[date.kind] ?? 'Date')}
                  subtitle={dateLine(
                    null,
                    date.month,
                    date.day,
                    date.days ?? null,
                    date.turns ?? null,
                    date.kind,
                    date.year,
                  )}
                  trailing={date.remind ? undefined : <Text color="secondary">No reminder</Text>}
                />
              ))}
            </List>
          </Section>
        ) : null}

        {details.channels.length ? (
          <Section title="Contact">
            <List>
              {details.channels.map((channel) => (
                <ListRow
                  key={channel.id}
                  title={
                    channel.href ? (
                      <Link href={channel.href} target={channel.href.startsWith('http') ? '_blank' : undefined}>
                        {channel.value}
                      </Link>
                    ) : (
                      channel.value
                    )
                  }
                  subtitle={[channelLabel[channel.kind], channel.label, channel.isPrimary ? 'Main' : null]
                    .filter(Boolean)
                    .join(' · ')}
                />
              ))}
            </List>
          </Section>
        ) : null}

        {details.addresses.length ? (
          <Section title="Addresses">
            <List>
              {details.addresses.map((address) => (
                <ListRow key={address.id} title={address.label ?? 'Address'} subtitle={addressText(address)} />
              ))}
            </List>
          </Section>
        ) : null}

        <Section title="Relationships" count={edges.length || undefined}>
          <Stack gap="md">
            {edges.length ? (
              <List>
                {edges.map((edge) => (
                  <ListRow
                    key={edge.id}
                    title={<Link href={`/people/${edge.personId}`}>{edge.name}</Link>}
                    subtitle={edge.label}
                    trailing={
                      <Button
                        size="sm"
                        variant="plain"
                        tone="critical"
                        onPress={() => router.delete(`${base}/relationships/${edge.id}`, keep)}
                      >
                        Remove
                      </Button>
                    }
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">No relationships yet.</Text>
            )}
            <Row>
              <Button variant="tinted" icon="plus" onPress={() => setLinking(true)}>
                Add a relationship
              </Button>
            </Row>
          </Stack>
        </Section>

        {details.fields.length || groupNames.length || person.bio ? (
          <Section title="About">
            <Stack gap="md">
              {details.fields.length || groupNames.length ? (
                <List>
                  {groupNames.length ? <ListRow title="Groups" subtitle={groupNames.join(', ')} /> : null}
                  {details.fields.map((field) => (
                    <ListRow key={field.id} title={field.label} subtitle={field.value} />
                  ))}
                </List>
              ) : null}
              {person.bio ? <Text>{person.bio}</Text> : null}
            </Stack>
          </Section>
        ) : null}

        <Section title="History" count={timeline.length || undefined}>
          {timeline.length ? (
            <List>
              {timeline.map((event) => (
                <ListRow
                  key={event.id}
                  title={event.summary ?? eventKind[event.kind]}
                  subtitle={`${formatDateTime(event.at)}${event.summary ? ` · ${eventKind[event.kind]}` : ''}`}
                  trailing={
                    <Button
                      size="sm"
                      variant="plain"
                      tone="critical"
                      onPress={() => router.delete(`${base}/contact/${event.id}`, keep)}
                    >
                      Remove
                    </Button>
                  }
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">No contact logged yet.</Text>
          )}
        </Section>
      </Stack>

      <Sheet isOpen={logging} onOpenChange={setLogging} title="Log contact">
        {logging ? <LogForm base={base} onDone={() => setLogging(false)} /> : null}
      </Sheet>
      <Sheet isOpen={linking} onOpenChange={setLinking} title="Add a relationship">
        {linking ? <LinkForm base={base} self={person} types={types} onDone={() => setLinking(false)} /> : null}
      </Sheet>
      <Sheet isOpen={trashing} onOpenChange={setTrashing} title={`Move ${person.displayName} to the trash?`}>
        <Stack gap="lg">
          <Text>
            Their open reminders are discarded. You can restore them from the trash for 30 days; after that they are
            deleted for good.
          </Text>
          <Row gap="sm">
            <Button variant="primary" tone="critical" onPress={() => router.delete(base)}>
              Move to trash
            </Button>
            <Button variant="secondary" onPress={() => setTrashing(false)}>
              Cancel
            </Button>
          </Row>
        </Stack>
      </Sheet>
    </Page>
  );
}

function LogForm({ base, onDone }: { base: string; onDone: () => void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [summary, setSummary] = useState('');
  const [busy, setBusy] = useState(false);
  return (
    <Form
      aria-label="Log contact"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        router.post(`${base}/contact`, { summary }, { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) });
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <TextField
            label="What happened"
            name="summary"
            value={summary}
            onChange={setSummary}
            maxLength={500}
            description="Optional. A call, a coffee, a message."
          />
        </FormRow>
        <Row gap="sm">
          <Button type="submit" variant="primary" isDisabled={busy}>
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

interface Found {
  id: number;
  name: string;
  organization: string | null;
}

function LinkForm({
  base,
  self,
  types,
  onDone,
}: {
  base: string;
  self: PersonValue;
  types: RelationshipKind[];
  onDone: () => void;
}) {
  const errors = usePage<Props>().props.errors ?? {};
  const [q, setQ] = useState('');
  const [found, setFound] = useState<Found[]>([]);
  const [picked, setPicked] = useState<Found | null>(null);
  const [typeId, setTypeId] = useState<number>(types[0]?.id ?? 0);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!q.trim()) return;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      fetch(`/people/search?q=${encodeURIComponent(q)}`, {
        signal: controller.signal,
        headers: { Accept: 'application/json' },
      })
        .then((response) => (response.ok ? response.json() : []))
        .then((rows: Found[]) => setFound(rows.filter((row) => row.id !== self.id)))
        .catch(() => undefined);
    }, 200);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [q, self.id]);

  const kind = types.find((type) => type.id === typeId);
  return (
    <Form
      aria-label="Add a relationship"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        if (!picked) return;
        setBusy(true);
        router.post(
          `${base}/relationships`,
          { person_id: picked.id, type_id: typeId },
          { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) },
        );
      }}
    >
      <Stack gap="lg">
        {picked ? (
          <List>
            <ListRow
              title={picked.name}
              subtitle={picked.organization ?? undefined}
              trailing={
                <Button size="sm" variant="plain" onPress={() => setPicked(null)}>
                  Change
                </Button>
              }
            />
          </List>
        ) : (
          <Stack gap="sm">
            <SearchField
              autoFocus
              variant="inline"
              aria-label="Find a person"
              placeholder="Find a person"
              value={q}
              onChange={setQ}
            />
            {q.trim() && found.length ? (
              <List>
                {found.map((row) => (
                  <ListRow
                    key={row.id}
                    title={row.name}
                    subtitle={row.organization ?? undefined}
                    onPress={() => setPicked(row)}
                  />
                ))}
              </List>
            ) : q.trim() ? (
              <Text color="secondary">No one by that name. Add them to People first.</Text>
            ) : null}
          </Stack>
        )}
        <Select
          label={picked ? `${picked.name} is ${self.displayName}'s` : 'Relationship'}
          name="type_id"
          items={types.map((type) => ({ id: String(type.id), label: type.label }))}
          selectedKey={String(typeId)}
          onSelectionChange={(key) => key && setTypeId(Number(key))}
          description={
            picked && kind && !kind.symmetric
              ? `So ${self.displayName} is ${picked.name}'s ${kind.inverseLabel.toLowerCase()}.`
              : undefined
          }
        />
        {errors.person_id ? <Banner tone="critical">{errors.person_id}</Banner> : null}
        <Row gap="sm">
          <Button type="submit" variant="primary" isDisabled={busy || !picked}>
            Add
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
        </Row>
      </Stack>
    </Form>
  );
}
