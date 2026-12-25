import { useState, type FormEvent } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  Link,
  List,
  ListRow,
  MediaFrame,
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
  Text,
  TextArea,
} from '@anaya/ui';
import { fileUrl, inFlight, noteSource, statusChip, type NoteKind } from '@/domain/notes';
import { formatDateTime, formatRelative } from '@/lib/format';
import { NoteAdd } from '@/patterns/NoteAdd';
import { useLive } from '@/lib/live';

interface Note {
  id: number;
  kind: NoteKind;
  title: string;
  caption: string | null;
  summary: string | null;
  tags: string[];
  aliases: string[];
  entities: string[];
  text: string | null;
  userNotes: string | null;
  status: string;
  error: string | null;
  sourceUrl: string | null;
  host: string | null;
  fileName: string | null;
  mime: string | null;
  sizeBytes: number;
  hasFile: boolean;
  inline: boolean;
  packet: { id: number; title: string } | null;
  createdAt: string;
  deletedAt: string | null;
}

interface Props {
  note: Note;
  maxUserNotes: number;
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;
const PEEK = 1_600;

function frameKind(note: Note): 'image' | 'video' | 'pdf' | null {
  if (!note.hasFile || !note.inline) return null;
  if (note.kind === 'image') return 'image';
  if (note.kind === 'video') return 'video';
  if (note.mime === 'application/pdf') return 'pdf';
  return null;
}

export default function NotesShow() {
  useLive(['notes']);
  const { note, maxUserNotes, status, error } = usePage<Props>().props;
  const [editingMine, setEditingMine] = useState(false);
  const [editingText, setEditingText] = useState(false);
  const [adding, setAdding] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const base = `/notes/${note.id}`;
  const trashed = note.deletedAt !== null;
  const chip = statusChip(note.status);
  const frame = frameKind(note);
  const text = note.text ?? '';
  const long = text.length > PEEK;

  usePoll(inFlight(note.status) ? 2_000 : 15_000, { only: ['note'] });

  return (
    <Page width="readable">
      <Head title={note.title} />
      <PageHeader
        title={note.title}
        subtitle={[noteSource(note), formatRelative(note.createdAt)].join(' · ')}
        actions={
          <Row gap="sm">
            {note.sourceUrl ? (
              <Button
                variant="tinted"
                icon="arrow-up-right"
                onPress={() => window.open(note.sourceUrl!, '_blank', 'noopener')}
              >
                Open link
              </Button>
            ) : null}
            {note.hasFile ? (
              <Button variant="tinted" icon="download" onPress={() => window.open(fileUrl(note.id, true), '_self')}>
                Download
              </Button>
            ) : null}
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${note.title}`} />
              <Menu>
                {trashed ? (
                  <MenuItem id="restore" label="Restore" onAction={() => router.post(`${base}/restore`, {}, keep)} />
                ) : (
                  <>
                    <MenuItem id="add" label="Add more beside it" onAction={() => setAdding(true)} />
                    <MenuItem id="edit" label="Edit the text" onAction={() => setEditingText(true)} />
                    <MenuItem
                      id="tasks"
                      label="Find tasks in it"
                      onAction={() => router.post(`${base}/tasks`, {}, keep)}
                    />
                    <MenuItem
                      id="reindex"
                      label="Read it again"
                      onAction={() => router.post(`${base}/reindex`, {}, keep)}
                    />
                  </>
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
        {trashed ? (
          <Banner tone="warning">This note is in the trash. Restore it to edit it or find it in search.</Banner>
        ) : null}
        {note.status === 'failed' ? (
          <Banner tone="critical">{note.error ?? 'Anaya couldn’t read this note.'} Read it again from the menu.</Banner>
        ) : chip ? (
          <Row gap="sm" align="center">
            <StatusLabel tone={chip.tone} label={chip.label} />
            <Text color="secondary">This page updates when it’s done.</Text>
          </Row>
        ) : null}
        {note.packet ? (
          <Text color="secondary">
            Part of <Link href={`/notes/packets/${note.packet.id}`}>{note.packet.title}</Link>
          </Text>
        ) : null}

        {frame ? (
          <MediaFrame kind={frame} src={fileUrl(note.id)} alt={note.caption ?? note.title} title={note.title} />
        ) : null}

        {note.summary ? (
          <Section title="Summary">
            <Stack gap="md">
              <Prose>{note.summary}</Prose>
              {note.tags.length ? (
                <Row gap="sm" wrap>
                  {note.tags.map((tag) => (
                    <Link key={tag} href={`/notes?q=${encodeURIComponent(tag)}`}>
                      {`#${tag}`}
                    </Link>
                  ))}
                </Row>
              ) : null}
            </Stack>
          </Section>
        ) : null}

        <Section title="My notes">
          {editingMine ? (
            <MineForm
              base={base}
              value={note.userNotes ?? ''}
              max={maxUserNotes}
              onDone={() => setEditingMine(false)}
            />
          ) : (
            <Stack gap="md">
              {note.userNotes ? (
                <Prose>{note.userNotes}</Prose>
              ) : (
                <Text color="secondary">Nothing yet. What you write here is searchable.</Text>
              )}
              {!trashed ? (
                <Row>
                  <Button variant="tinted" onPress={() => setEditingMine(true)}>
                    {note.userNotes ? 'Edit' : 'Add notes'}
                  </Button>
                </Row>
              ) : null}
            </Stack>
          )}
        </Section>

        {text ? (
          <Section title={note.kind === 'link' ? 'From the page' : note.kind === 'image' ? 'What’s in it' : 'Text'}>
            <Stack gap="md">
              <Prose mono={note.kind === 'text' && /^\s*[{[<]/.test(text)}>
                {long && !showAll ? `${text.slice(0, PEEK)}…` : text}
              </Prose>
              {long ? (
                <Row>
                  <Button variant="plain" onPress={() => setShowAll((value) => !value)}>
                    {showAll ? 'Show less' : `Show all ${text.length.toLocaleString()} characters`}
                  </Button>
                </Row>
              ) : null}
            </Stack>
          </Section>
        ) : null}

        {note.entities.length || note.aliases.length ? (
          <Section title="Found by">
            <List>
              {note.entities.length ? <ListRow title="Names in it" subtitle={note.entities.join(', ')} /> : null}
              {note.aliases.length ? <ListRow title="Also searched as" subtitle={note.aliases.join(', ')} /> : null}
            </List>
          </Section>
        ) : null}

        <Text variant="footnote" color="secondary">
          Added {formatDateTime(note.createdAt)}
          {note.fileName ? ` · ${note.fileName}` : ''}
        </Text>
      </Stack>

      <NoteAdd
        isOpen={adding}
        action={`${base}/add`}
        title={note.packet ? `Add to ${note.packet.title}` : `Add beside ${note.title}`}
        warning={
          note.packet
            ? undefined
            : 'This note becomes a packet. It moves inside with everything you add, and the packet gets its own summary and search entry.'
        }
        onClose={() => setAdding(false)}
      />
      <Sheet isOpen={editingText} onOpenChange={setEditingText} title="Edit the text" size="lg">
        {editingText ? <TextForm base={base} value={text} onDone={() => setEditingText(false)} /> : null}
      </Sheet>
      <Sheet
        isOpen={confirming}
        onOpenChange={setConfirming}
        title={trashed ? `Delete ${note.title} for good?` : `Move ${note.title} to the trash?`}
      >
        <Stack gap="lg">
          <Text>
            {trashed
              ? 'The note and its file are deleted. This can’t be undone.'
              : 'It leaves search now and is deleted for good after 30 days unless you restore it.'}
          </Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setConfirming(false)}>
              Cancel
            </Button>
            <Button variant="primary" tone="critical" onPress={() => router.delete(base)}>
              {trashed ? 'Delete for good' : 'Move to trash'}
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}

function MineForm({ base, value, max, onDone }: { base: string; value: string; max: number; onDone(): void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [mine, setMine] = useState(value);
  const [busy, setBusy] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    router.put(`${base}/mine`, { user_notes: mine }, { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) });
  };
  return (
    <Form aria-label="My notes" onSubmit={submit} validationErrors={errors}>
      <FormSection
        footer={`${mine.length.toLocaleString()} of ${max.toLocaleString()} characters. Saving updates search.`}
      >
        <FormRow>
          <TextArea
            label="My notes"
            name="user_notes"
            rows={6}
            autoFocus
            maxLength={max}
            value={mine}
            errorMessage={errors.user_notes}
            onChange={setMine}
          />
        </FormRow>
        <FormRow variant="actions">
          <Button variant="plain" onPress={onDone}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" isPending={busy} isDisabled={mine === value}>
            Save
          </Button>
        </FormRow>
      </FormSection>
    </Form>
  );
}

function TextForm({ base, value, onDone }: { base: string; value: string; onDone(): void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [text, setText] = useState(value);
  const [busy, setBusy] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    router.put(`${base}/text`, { text }, { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) });
  };
  return (
    <Form aria-label="Edit the text" onSubmit={submit} validationErrors={errors}>
      <Stack gap="lg">
        <FormSection footer="Saving writes a new title, summary and tags from your edit.">
          <FormRow>
            <TextArea label="Text" name="text" rows={16} value={text} errorMessage={errors.text} onChange={setText} />
          </FormRow>
        </FormSection>
        <FormRow variant="actions">
          <Button variant="plain" onPress={onDone}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" isPending={busy} isDisabled={!text.trim() || text === value}>
            Save
          </Button>
        </FormRow>
      </Stack>
    </Form>
  );
}
