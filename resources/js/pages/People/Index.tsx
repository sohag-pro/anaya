import { useEffect, useRef, useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Dot,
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
  SegmentedControl,
  Select,
  Stack,
  Symbol,
  Text,
} from '@anaya/ui';
import {
  cadenceLabel,
  cadenceLine,
  cadenceTone,
  channelLabel,
  nextDateLine,
  roleLine,
  type Group,
  type PersonRow,
} from '@/domain/people';
import { useLive } from '@/lib/live';

type Filter = 'all' | 'overdue' | 'upcoming' | 'vip';
type Sort = 'name' | 'contact' | 'next_date';

interface Props {
  people: PersonRow[];
  total: number;
  trashed: number;
  overdue: number;
  groups: Group[];
  query: { q: string | null; filter: Filter; group: number | null; sort: Sort };
  status: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true };
const sorts = [
  { id: 'name', label: 'Name' },
  { id: 'contact', label: 'Longest since contact' },
  { id: 'next_date', label: 'Next date' },
];

function subtitle(person: PersonRow): string | undefined {
  const parts: string[] = [];
  const role = roleLine(person.jobTitle, person.organization);
  if (role) parts.push(role);
  if (person.cadence?.state === 'overdue') parts.push(cadenceLine(person.cadence));
  else if (person.nextDate && person.nextDate.days <= 30) parts.push(nextDateLine(person.nextDate));
  else if (person.channel) parts.push(`${channelLabel[person.channel.kind] ?? 'Contact'} ${person.channel.value}`);
  return parts.join(' · ') || undefined;
}

export default function PeopleIndex() {
  useLive(['people']);
  const { people, total, trashed, overdue, groups, query, status } = usePage<Props>().props;
  const [q, setQ] = useState(query.q ?? '');
  const first = useRef(true);

  const visit = (changes: Partial<{ q: string; filter: Filter; group: number | null; sort: Sort }>) => {
    const next = { q, filter: query.filter, group: query.group, sort: query.sort, ...changes };
    const params: Record<string, string> = {};
    if (next.q) params.q = next.q;
    if (next.filter !== 'all') params.filter = next.filter;
    if (next.group) params.group = String(next.group);
    if (next.sort !== 'name') params.sort = next.sort;
    router.get('/people', params, keep);
  };

  // Search as the owner types, a beat after the last key.
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const timer = setTimeout(() => visit({ q }), 250);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);

  const filtered = Boolean(query.q || query.filter !== 'all' || query.group);

  return (
    <Page width="readable">
      <Head title="People" />
      <PageHeader
        title="People"
        subtitle={
          total ? `${total === 1 ? '1 person' : `${total} people`}${overdue ? ` · ${overdue} overdue` : ''}` : undefined
        }
        actions={
          <Row gap="sm">
            <Button variant="primary" icon="plus" onPress={() => router.visit('/people/new')}>
              Add person
            </Button>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label="More for People" />
              <Menu>
                <MenuItem
                  id="settings"
                  label="Groups and relationships"
                  onAction={() => router.visit('/settings/people')}
                />
                <MenuItem
                  id="trash"
                  label={trashed ? `Trash (${trashed})` : 'Trash'}
                  onAction={() => router.visit('/people/trash')}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        <Stack gap="md">
          <SearchField
            variant="inline"
            aria-label="Search people"
            placeholder="Search names, places and contacts"
            value={q}
            onChange={setQ}
          />
          <Row gap="sm" wrap align="center">
            <SegmentedControl
              label="Show"
              items={[
                { id: 'all', label: 'All' },
                { id: 'overdue', label: overdue ? `Overdue (${overdue})` : 'Overdue' },
                { id: 'upcoming', label: 'Dates soon' },
                { id: 'vip', label: 'VIP' },
              ]}
              selectedKey={query.filter}
              onSelectionChange={(key) => visit({ filter: key as Filter })}
            />
          </Row>
          <Row gap="sm" wrap>
            {groups.length ? (
              <Select
                label="Group"
                items={[
                  { id: 'all', label: 'Every group' },
                  ...groups.map((group) => ({ id: String(group.id), label: group.name })),
                ]}
                selectedKey={query.group ? String(query.group) : 'all'}
                onSelectionChange={(key) => visit({ group: key && key !== 'all' ? Number(key) : null })}
              />
            ) : null}
            <Select
              label="Sort by"
              items={sorts}
              selectedKey={query.sort}
              onSelectionChange={(key) => key && visit({ sort: key as Sort })}
            />
          </Row>
        </Stack>

        <Section title="Everyone" count={people.length || undefined}>
          {people.length === 0 ? (
            <Stack gap="md">
              <Text color="secondary">
                {total === 0
                  ? 'No one yet. Add the people you want to keep in touch with, with their birthdays and how often to check in.'
                  : filtered
                    ? 'No one matches. Clear the search or the filter.'
                    : 'No one here.'}
              </Text>
              {filtered ? (
                <Row>
                  <Button
                    variant="tinted"
                    onPress={() => {
                      setQ('');
                      router.get('/people', {}, keep);
                    }}
                  >
                    Clear
                  </Button>
                </Row>
              ) : null}
            </Stack>
          ) : (
            <List>
              {people.map((person) => (
                <ListRow
                  key={person.id}
                  leading={<Symbol icon="people" hue={person.vip ? 'yellow' : 'purple'} />}
                  title={person.vip ? `${person.name} · VIP` : person.name}
                  subtitle={subtitle(person)}
                  trailing={
                    person.cadence ? (
                      <Dot tone={cadenceTone[person.cadence.state]} label={cadenceLabel[person.cadence.state]} />
                    ) : undefined
                  }
                  onPress={() => router.visit(`/people/${person.id}`)}
                />
              ))}
            </List>
          )}
        </Section>
      </Stack>
    </Page>
  );
}
