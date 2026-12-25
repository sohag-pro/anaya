import { useEffect, useRef, useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Grid,
  List,
  ListRow,
  MediaCard,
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
  StatusLabel,
  Symbol,
  Text,
  useShell,
} from '@anaya/ui';
import {
  fileUrl,
  inFlight,
  itemCount,
  kindHue,
  kindIcon,
  noteSource,
  statusChip,
  type Item,
  type NoteCard,
  type PacketCard,
} from '@/domain/notes';
import { formatRelative } from '@/lib/format';
import { NoteCapture, type CaptureSeed } from '@/patterns/NoteCapture';
import { useLive } from '@/lib/live';
import { takeCreate } from '@/lib/url';

interface Props {
  items: Item[];
  hasMore: boolean;
  inFlight: NoteCard[];
  counts: Record<string, number>;
  trashed: number;
  query: { q: string | null; kind: string | null; more: number };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true };

const filters = [
  { id: 'all', label: 'All', count: '' },
  { id: 'image', label: 'Images', count: 'image' },
  { id: 'text', label: 'Text', count: 'text' },
  { id: 'doc', label: 'Documents', count: 'doc' },
  { id: 'link', label: 'Links', count: 'link' },
  { id: 'video', label: 'Videos', count: 'video' },
  { id: 'packet', label: 'Packets', count: 'packet' },
];

function NoteTile({ note }: { note: NoteCard }) {
  const chip = statusChip(note.status);
  const meta = [noteSource(note), formatRelative(note.createdAt)];
  if (note.packet) meta.push(`In ${note.packet.title}`);
  return (
    <MediaCard
      href={`/notes/${note.id}`}
      title={note.title}
      subtitle={note.caption ?? undefined}
      meta={meta.join(' · ')}
      image={
        note.kind === 'image' && note.hasFile ? { src: fileUrl(note.id), alt: note.caption ?? note.title } : undefined
      }
      excerpt={note.kind === 'text' ? (note.excerpt ?? undefined) : undefined}
      symbol={<Symbol icon={kindIcon[note.kind]} hue={kindHue[note.kind]} size="lg" />}
      status={chip ? <StatusLabel tone={chip.tone} label={chip.label} /> : undefined}
    />
  );
}

function PacketTile({ packet }: { packet: PacketCard }) {
  const chip = statusChip(packet.status);
  return (
    <MediaCard
      stacked
      href={`/notes/packets/${packet.id}`}
      title={packet.title}
      subtitle={packet.caption ?? undefined}
      meta={`Packet · ${itemCount(packet.count)} · ${formatRelative(packet.createdAt)}`}
      image={packet.cover ? { src: fileUrl(packet.cover), alt: packet.title } : undefined}
      symbol={<Symbol icon={kindIcon.packet} hue={kindHue.packet} size="lg" />}
      status={chip ? <StatusLabel tone={chip.tone} label={chip.label} /> : undefined}
    />
  );
}

/** A single pasted web address opens the link tab; other text opens the text tab. */
function seedFromPaste(event: ClipboardEvent): CaptureSeed | null {
  const target = event.target as HTMLElement | null;
  if (target && (target.closest('input, textarea, [contenteditable="true"]') || target.closest('[role="dialog"]'))) {
    return null;
  }
  const files = Array.from(event.clipboardData?.files ?? []);
  if (files.length) return { tab: 'file', files };
  const text = event.clipboardData?.getData('text/plain')?.trim() ?? '';
  if (!text) return null;
  if (text.length < 2048 && /^https?:\/\/\S+$/i.test(text)) return { tab: 'link', url: text };
  return { tab: 'text', text };
}

export default function NotesIndex() {
  useLive(['notes']);
  const { items, hasMore, inFlight: flight, counts, trashed, query, status, error } = usePage<Props>().props;
  const [q, setQ] = useState(query.q ?? '');
  const [capture, setCapture] = useState<CaptureSeed | null>(() => (takeCreate() ? { tab: 'text' } : null));
  const first = useRef(true);
  const compact = useShell().densityComputed === 'compact';
  const busy = flight.some((note) => inFlight(note.status));

  usePoll(busy ? 3_000 : 20_000, { only: ['items', 'inFlight', 'counts'] });

  const visit = (changes: Partial<{ q: string; kind: string | null; more: number }>) => {
    const next = { q, kind: query.kind, more: 0, ...changes };
    const params: Record<string, string> = {};
    if (next.q) params.q = next.q;
    if (next.kind) params.kind = next.kind;
    if (next.more) params.more = String(next.more);
    router.get('/notes', params, keep);
  };

  // Search as the owner types, a beat after the last key.
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const timer = setTimeout(() => visit({ q }), 400);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);

  // Paste anywhere on the page to capture.
  useEffect(() => {
    const onPaste = (event: ClipboardEvent) => {
      const seed = seedFromPaste(event);
      if (seed) {
        event.preventDefault();
        setCapture(seed);
      }
    };
    document.addEventListener('paste', onPaste);
    return () => document.removeEventListener('paste', onPaste);
  }, []);

  const total = Object.entries(counts)
    .filter(([key]) => key !== 'packet')
    .reduce((sum, [, count]) => sum + count, 0);
  const subtitle = total
    ? [
        total === 1 ? '1 note' : `${total} notes`,
        counts.packet ? (counts.packet === 1 ? '1 packet' : `${counts.packet} packets`) : null,
      ]
        .filter(Boolean)
        .join(' · ')
    : undefined;
  const searching = Boolean(query.q || query.kind);
  const shown = filters.filter(
    (filter) => !filter.count || filter.id === query.kind || (counts[filter.count] ?? 0) > 0,
  );

  return (
    <Page>
      <Head title="Notes" />
      <PageHeader
        title="Notes"
        subtitle={subtitle}
        actions={
          <Row gap="sm">
            <Button variant="primary" icon="plus" onPress={() => setCapture({ tab: 'file' })}>
              Add
            </Button>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label="More for Notes" />
              <Menu>
                <MenuItem
                  id="trash"
                  label={trashed ? `Trash (${trashed})` : 'Trash'}
                  onAction={() => router.visit('/notes/trash')}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Stack gap="md">
          <SearchField
            variant="inline"
            aria-label="Search notes"
            placeholder="Search by words or meaning"
            value={q}
            onChange={setQ}
          />
          {compact ? (
            <Select
              label="Show"
              items={shown.map((filter) => ({ id: filter.id, label: filter.label }))}
              selectedKey={query.kind ?? 'all'}
              onSelectionChange={(key) => key !== null && visit({ kind: key === 'all' ? null : String(key) })}
            />
          ) : (
            <SegmentedControl
              label="Show"
              items={shown.map((filter) => ({ id: filter.id, label: filter.label }))}
              selectedKey={query.kind ?? 'all'}
              onSelectionChange={(key) => visit({ kind: key === 'all' ? null : String(key) })}
            />
          )}
        </Stack>

        {flight.length ? (
          <Section title="Reading now" count={flight.length}>
            <List>
              {flight.map((note) => {
                const chip = statusChip(note.status);
                return (
                  <ListRow
                    key={note.id}
                    leading={<Symbol icon={kindIcon[note.kind]} hue={kindHue[note.kind]} />}
                    title={note.title}
                    subtitle={note.status === 'failed' ? (note.error ?? 'Couldn’t read it.') : noteSource(note)}
                    trailing={chip ? <StatusLabel tone={chip.tone} label={chip.label} /> : undefined}
                    onPress={() => router.visit(`/notes/${note.id}`)}
                  />
                );
              })}
            </List>
          </Section>
        ) : null}

        {items.length ? (
          <Stack gap="lg">
            <Grid min="sm">
              {items.map((item) =>
                item.type === 'note' ? (
                  <NoteTile key={`note-${item.note.id}`} note={item.note} />
                ) : (
                  <PacketTile key={`packet-${item.packet.id}`} packet={item.packet} />
                ),
              )}
            </Grid>
            {hasMore ? (
              <Row>
                <Button variant="tinted" onPress={() => visit({ more: query.more + 1 })}>
                  Show more
                </Button>
              </Row>
            ) : null}
          </Stack>
        ) : (
          <Stack gap="md">
            <Text color="secondary">
              {searching
                ? 'Nothing matches. Try other words, or clear the search.'
                : 'Nothing saved yet. Add a photo, a PDF, a link or some text, or paste one anywhere on this page.'}
            </Text>
            {searching ? (
              <Row>
                <Button
                  variant="tinted"
                  onPress={() => {
                    setQ('');
                    router.get('/notes', {}, keep);
                  }}
                >
                  Clear
                </Button>
              </Row>
            ) : null}
          </Stack>
        )}
      </Stack>
      <NoteCapture seed={capture} onClose={() => setCapture(null)} />
    </Page>
  );
}
