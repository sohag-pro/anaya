import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  FormRow,
  Grid,
  Link,
  MediaCard,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
} from '@anaya/ui';
import { fileUrl, inFlight, itemCount, kindHue, kindIcon, noteSource, statusChip, type NoteCard } from '@/domain/notes';
import { formatRelative } from '@/lib/format';
import { NoteAdd } from '@/patterns/NoteAdd';
import { useLive } from '@/lib/live';

interface Packet {
  id: number;
  title: string;
  userTitle: string;
  description: string | null;
  caption: string | null;
  summary: string | null;
  tags: string[];
  status: string;
  error: string | null;
  stuck: number;
  createdAt: string;
  deletedAt: string | null;
}

interface Props {
  packet: Packet;
  notes: NoteCard[];
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function NotesPacket() {
  useLive(['notes']);
  const { packet, notes, status, error } = usePage<Props>().props;
  const [adding, setAdding] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [withNotes, setWithNotes] = useState(false);
  const base = `/notes/packets/${packet.id}`;
  const trashed = packet.deletedAt !== null;
  const busy = inFlight(packet.status) || notes.some((note) => inFlight(note.status));
  const chip = statusChip(packet.status);

  usePoll(busy ? 3_000 : 20_000, { only: ['packet', 'notes'] });

  return (
    <Page>
      <Head title={packet.title} />
      <PageHeader
        title={packet.title}
        subtitle={`Packet · ${itemCount(notes.length)} · ${formatRelative(packet.createdAt)}`}
        actions={
          <Row gap="sm">
            {!trashed ? (
              <Button variant="tinted" icon="plus" onPress={() => setAdding(true)}>
                Add
              </Button>
            ) : null}
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${packet.title}`} />
              <Menu>
                {trashed ? (
                  <MenuItem id="restore" label="Restore" onAction={() => router.post(`${base}/restore`, {}, keep)} />
                ) : (
                  <MenuItem
                    id="reindex"
                    label={packet.stuck ? `Read ${packet.stuck} again and catalog` : 'Catalog again'}
                    onAction={() => router.post(`${base}/reindex`, {}, keep)}
                  />
                )}
                <MenuItem
                  id="delete"
                  label={trashed ? 'Delete for good' : 'Move to trash'}
                  destructive
                  onAction={() => setConfirming(true)}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {trashed ? <Banner tone="warning">This packet is in the trash.</Banner> : null}
        {packet.status === 'failed' ? (
          <Banner tone="critical">{packet.error ?? 'The catalog failed.'} Catalog it again from the menu.</Banner>
        ) : chip ? (
          <Row gap="sm" align="center">
            <StatusLabel tone={chip.tone} label={chip.label} />
            <Text color="secondary">The summary comes once every item is read.</Text>
          </Row>
        ) : null}

        {packet.summary || packet.description ? (
          <Section title="Summary">
            <Stack gap="md">
              {packet.summary ? <Prose>{packet.summary}</Prose> : null}
              {packet.description ? <Text color="secondary">Your description: {packet.description}</Text> : null}
              {packet.tags.length ? (
                <Row gap="sm" wrap>
                  {packet.tags.map((tag) => (
                    <Link key={tag} href={`/notes?kind=packet&q=${encodeURIComponent(tag)}`}>
                      {`#${tag}`}
                    </Link>
                  ))}
                </Row>
              ) : null}
            </Stack>
          </Section>
        ) : null}

        <Section title="In this packet" count={notes.length || undefined}>
          {notes.length ? (
            <Grid min="sm">
              {notes.map((note) => {
                const noteChip = statusChip(note.status);
                return (
                  <MediaCard
                    key={note.id}
                    href={`/notes/${note.id}`}
                    title={note.title}
                    subtitle={note.status === 'failed' ? (note.error ?? undefined) : (note.caption ?? undefined)}
                    meta={noteSource(note)}
                    image={
                      note.kind === 'image' && note.hasFile
                        ? { src: fileUrl(note.id), alt: note.caption ?? note.title }
                        : undefined
                    }
                    excerpt={note.kind === 'text' ? (note.excerpt ?? undefined) : undefined}
                    symbol={<Symbol icon={kindIcon[note.kind]} hue={kindHue[note.kind]} size="lg" />}
                    status={noteChip ? <StatusLabel tone={noteChip.tone} label={noteChip.label} /> : undefined}
                  />
                );
              })}
            </Grid>
          ) : (
            <Text color="secondary">Nothing in it yet.</Text>
          )}
        </Section>
      </Stack>

      <NoteAdd
        isOpen={adding}
        action={`${base}/add`}
        title={`Add to ${packet.title}`}
        onClose={() => setAdding(false)}
      />
      <Sheet
        isOpen={confirming}
        onOpenChange={setConfirming}
        title={trashed ? `Delete ${packet.title} for good?` : `Move ${packet.title} to the trash?`}
      >
        <Stack gap="lg">
          <Text>
            {trashed
              ? 'The packet is deleted. This can’t be undone.'
              : 'The packet leaves search and is deleted for good after 30 days unless you restore it.'}
          </Text>
          <Checkbox isSelected={withNotes} onChange={setWithNotes}>
            {trashed ? 'Also delete its items for good' : 'Also move its items to the trash'}
          </Checkbox>
          {!withNotes ? (
            <Text variant="footnote" color="secondary">
              Its items stay in Notes on their own.
            </Text>
          ) : null}
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setConfirming(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() => router.delete(base, { data: { with_notes: withNotes } })}
            >
              {trashed ? 'Delete for good' : 'Move to trash'}
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}
