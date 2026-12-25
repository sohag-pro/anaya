import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, List, ListRow, Page, PageHeader, Row, Section, Stack, Symbol, Text } from '@anaya/ui';
import { itemCount, kindHue, kindIcon, noteSource, type NoteCard, type PacketCard } from '@/domain/notes';
import { formatRelative } from '@/lib/format';

interface Props {
  notes: NoteCard[];
  packets: PacketCard[];
  days: number;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

function left(deletedAt: string | null, days: number): string {
  if (!deletedAt) return '';
  const gone = new Date(deletedAt).getTime() + days * 86_400_000;
  const remaining = Math.max(0, Math.ceil((gone - Date.now()) / 86_400_000));
  return remaining <= 1 ? 'deleted for good tomorrow' : `deleted for good in ${remaining} days`;
}

export default function NotesTrash() {
  const { notes, packets, days, status, error } = usePage<Props>().props;
  const empty = notes.length === 0 && packets.length === 0;

  return (
    <Page width="readable">
      <Head title="Trash · Notes" />
      <PageHeader title="Trash" subtitle={`Notes here are deleted for good ${days} days after you trash them.`} />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {empty ? <Text color="secondary">The trash is empty.</Text> : null}
        {packets.length ? (
          <Section title="Packets" count={packets.length}>
            <List>
              {packets.map((packet) => (
                <ListRow
                  key={packet.id}
                  leading={<Symbol icon={kindIcon.packet} hue={kindHue.packet} />}
                  title={packet.title}
                  subtitle={`${itemCount(packet.count)} · trashed ${formatRelative(packet.deletedAt ?? packet.createdAt)}, ${left(packet.deletedAt, days)}`}
                  trailing={
                    <Row gap="sm">
                      <Button
                        size="sm"
                        variant="tinted"
                        onPress={() => router.post(`/notes/packets/${packet.id}/restore`, {}, keep)}
                      >
                        Restore
                      </Button>
                      <Button size="sm" variant="plain" onPress={() => router.visit(`/notes/packets/${packet.id}`)}>
                        Open
                      </Button>
                    </Row>
                  }
                />
              ))}
            </List>
          </Section>
        ) : null}
        {notes.length ? (
          <Section title="Notes" count={notes.length}>
            <List>
              {notes.map((note) => (
                <ListRow
                  key={note.id}
                  leading={<Symbol icon={kindIcon[note.kind]} hue={kindHue[note.kind]} />}
                  title={note.title}
                  subtitle={`${noteSource(note)} · ${left(note.deletedAt, days)}`}
                  trailing={
                    <Row gap="sm">
                      <Button
                        size="sm"
                        variant="tinted"
                        onPress={() => router.post(`/notes/${note.id}/restore`, {}, keep)}
                      >
                        Restore
                      </Button>
                      <Button size="sm" variant="plain" onPress={() => router.visit(`/notes/${note.id}`)}>
                        Open
                      </Button>
                    </Row>
                  }
                />
              ))}
            </List>
          </Section>
        ) : null}
        <Row>
          <Button variant="plain" onPress={() => router.visit('/notes')}>
            Back to Notes
          </Button>
        </Row>
      </Stack>
    </Page>
  );
}
