import { useEffect, useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Card,
  Columns,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Text,
  TextArea,
  TextField,
  useShell,
} from '@anaya/ui';
import {
  groupSessions,
  isWaiting,
  sessionTitle,
  type AssistantMessage,
  type AssistantSession,
  type SearchHit,
} from '@/domain/assistant';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { AssistantReply } from '@/patterns/AssistantReply';

interface Props {
  configured: boolean;
  sessions: AssistantSession[];
  current: AssistantSession | null;
  messages: AssistantMessage[];
  highlight: number | null;
  prompts: string[];
  notesPrefix: string;
  maxChars: number;
  ask: string | null;
  search: { q: string | null; hits: SearchHit[] };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;
/** How often the page checks on a pending reply when live updates are off. */
const POLL_MS = 3000;

export default function AssistantIndex() {
  useLive(['assistant']);
  const { configured, sessions, current, messages, prompts, notesPrefix, maxChars, ask, search, status, error } =
    usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  const [text, setText] = useState(ask ?? '');
  const [sending, setSending] = useState(false);
  const [listOpen, setListOpen] = useState(false);
  const [renaming, setRenaming] = useState(false);

  useEffect(() => {
    if (!isWaiting(messages)) return;
    const timer = setInterval(() => router.reload({ only: ['messages', 'sessions', 'current'] }), POLL_MS);
    return () => clearInterval(timer);
  }, [messages]);

  const send = (value: string) =>
    router.post(
      '/assistant/messages',
      { text: value, session_id: current?.id ?? null },
      {
        preserveScroll: true,
        onStart: () => setSending(true),
        onFinish: () => setSending(false),
        onSuccess: () => setText(''),
      },
    );
  const startNew = () => router.post('/assistant/sessions', {}, keep);
  const sessionAction = (action: 'archive' | 'hide') =>
    current && router.post(`/assistant/sessions/${current.id}/${action}`, {}, keep);
  const open = (id: number) => {
    setListOpen(false);
    router.get('/assistant', { session: id }, keep);
  };

  const length = text.trim().length;
  const tooLong = length > maxChars;
  const conversations = <SessionList sessions={sessions} current={current} search={search} onOpen={open} />;

  const conversation = (
    <Stack gap="lg">
      {current?.archived ? (
        <Banner tone="info">This conversation is archived. Send a message to open it again.</Banner>
      ) : null}
      {messages.length ? (
        <Stack gap="md">
          {messages.map((message) => (
            <AssistantReply key={message.id} message={message} />
          ))}
        </Stack>
      ) : (
        <Text color="secondary">
          Ask a question, tell me something to save, or start with one of the prompts below.
        </Text>
      )}

      <Card>
        <Stack gap="md">
          <TextArea
            label="Message"
            rows={3}
            value={text}
            onChange={setText}
            isInvalid={tooLong}
            errorMessage={tooLong ? `Keep it under ${maxChars} characters.` : undefined}
            placeholder="Ask, or say what to save: remind me to…, note that…, 450 lunch"
            description="Personal details are hidden before anything reaches a model. Wrap anything else ||like this|| to hide it too."
          />
          <Row gap="sm" wrap justify="between">
            <Row gap="sm" wrap>
              {prompts.map((prompt) => (
                <Button key={prompt} variant="secondary" size="sm" isDisabled={sending} onPress={() => send(prompt)}>
                  {prompt}
                </Button>
              ))}
              <Button variant="secondary" size="sm" onPress={() => setText(`${notesPrefix} `)}>
                Ask my notes
              </Button>
            </Row>
            <Button
              variant="primary"
              isPending={sending}
              isDisabled={length === 0 || tooLong}
              onPress={() => send(text)}
            >
              Send
            </Button>
          </Row>
        </Stack>
      </Card>

      {current && current.messageCount > 0 ? (
        <Row gap="sm" wrap>
          <Button variant="plain" size="sm" onPress={() => setRenaming(true)}>
            Rename
          </Button>
          {current.archived ? null : (
            <Button variant="plain" size="sm" onPress={() => sessionAction('archive')}>
              Archive
            </Button>
          )}
          <Button variant="plain" size="sm" tone="critical" onPress={() => sessionAction('hide')}>
            Remove from the list
          </Button>
        </Row>
      ) : null}
    </Stack>
  );

  return (
    <Page>
      <Head title="Assistant" />
      <PageHeader
        title="Assistant"
        subtitle={current ? sessionTitle(current) : 'Ask about your notes, tasks, people and spending.'}
        actions={
          <Row gap="sm">
            {compact ? (
              <Button variant="secondary" onPress={() => setListOpen(true)}>
                Conversations
              </Button>
            ) : null}
            <Button variant="secondary" onPress={startNew}>
              New conversation
            </Button>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {configured ? null : (
          <Banner tone="info">
            No model is set up, so questions go unanswered. Briefs, the limit outlook, typed spends such as "450 lunch"
            and day plans still work. Add an OpenRouter or Anthropic key on the server.
          </Banner>
        )}

        {compact ? (
          conversation
        ) : (
          <Columns ratio="1:2">
            {conversations}
            {conversation}
          </Columns>
        )}
      </Stack>

      <Sheet size="md" isOpen={listOpen} onOpenChange={setListOpen} title="Conversations">
        {conversations}
      </Sheet>
      {current ? <RenameSheet session={current} isOpen={renaming} onOpenChange={setRenaming} /> : null}
    </Page>
  );
}

function SessionList({
  sessions,
  current,
  search,
  onOpen,
}: {
  sessions: AssistantSession[];
  current: AssistantSession | null;
  search: Props['search'];
  onOpen(id: number): void;
}) {
  const [q, setQ] = useState(search.q ?? '');
  const go = (value: string | undefined) =>
    router.get('/assistant', { ...(current ? { session: current.id } : {}), ...(value ? { q: value } : {}) }, keep);

  return (
    <Stack gap="lg">
      <SearchField
        variant="inline"
        aria-label="Search conversations"
        placeholder="Search conversations"
        value={q}
        onChange={setQ}
        onSubmit={() => go(q.trim() || undefined)}
        onClear={() => go(undefined)}
      />
      {search.q ? (
        <Section title="Found" count={search.hits.length || undefined}>
          {search.hits.length ? (
            <List>
              {search.hits.map((hit) => (
                <ListRow
                  key={hit.messageId}
                  title={hit.sessionTitle?.trim() || 'Conversation'}
                  subtitle={`${hit.role === 'owner' ? 'You' : 'Assistant'}: ${hit.body}`}
                  onPress={() => onOpen(hit.sessionId)}
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">Nothing matches.</Text>
          )}
        </Section>
      ) : null}
      {sessions.length ? (
        groupSessions(sessions).map(({ group, sessions: items }) => (
          <Section key={group} title={group}>
            <List>
              {items.map((session) => (
                <ListRow
                  key={session.id}
                  title={sessionTitle(session)}
                  subtitle={
                    session.summary ?? (session.lastMessageAt ? formatRelative(session.lastMessageAt) : undefined)
                  }
                  trailing={session.id === current?.id ? <StatusLabel tone="info" label="Showing" /> : undefined}
                  onPress={() => onOpen(session.id)}
                />
              ))}
            </List>
          </Section>
        ))
      ) : (
        <Text color="secondary">No conversations yet.</Text>
      )}
    </Stack>
  );
}

function RenameSheet({
  session,
  isOpen,
  onOpenChange,
}: {
  session: AssistantSession;
  isOpen: boolean;
  onOpenChange(open: boolean): void;
}) {
  const [title, setTitle] = useState(session.title ?? '');
  const save = () =>
    router.put(`/assistant/sessions/${session.id}`, { title }, { ...keep, onSuccess: () => onOpenChange(false) });
  return (
    <Sheet
      size="sm"
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      title="Rename conversation"
      footer={
        <Row gap="sm" justify="end">
          <Button variant="secondary" onPress={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" onPress={save}>
            Save
          </Button>
        </Row>
      }
    >
      <TextField label="Title" value={title} onChange={setTitle} maxLength={60} />
    </Sheet>
  );
}
