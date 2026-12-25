import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Link,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SegmentedControl,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Text,
  useShell,
} from '@anaya/ui';
import {
  detailLine,
  directions,
  messageTitle,
  noteHref,
  preview,
  statusChip,
  windowLine,
  type WaWindow,
  type WhatsAppMessage,
} from '@/domain/whatsapp';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  configured: boolean;
  window: WaWindow;
  messages: WhatsAppMessage[];
  pagination: { page: number; perPage: number; total: number };
  filters: { direction: 'in' | 'out' | null };
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true };

export default function WhatsAppIndex() {
  useLive(['whatsapp', 'tick']);
  const { configured, window, messages, pagination, filters } = usePage<Props>().props;
  const [open, setOpen] = useState<WhatsAppMessage | null>(null);
  const pages = Math.max(1, Math.ceil(pagination.total / pagination.perPage));
  const compact = useShell().densityComputed === 'compact';
  const state = windowLine(window);

  const go = (changes: Partial<{ direction: string | null; page: number }>) => {
    const next = { direction: filters.direction as string | null, page: 1, ...changes };
    const params: Record<string, string> = {};
    if (next.direction) params.direction = next.direction;
    if (next.page > 1) params.page = String(next.page);
    router.get('/whatsapp', params, keep);
  };
  const pick = (key: string | number | null) =>
    key !== null && go({ direction: key === 'all' ? null : String(key) });

  return (
    <Page>
      <Head title="WhatsApp" />
      <PageHeader
        title="WhatsApp"
        subtitle={pagination.total === 1 ? '1 message' : `${pagination.total} messages`}
      />
      <Stack gap="section">
        {configured ? null : (
          <Banner tone="info">
            WhatsApp is off. Set the WHATSAPP_ variables on the server and point the Meta webhook at
            /api/whatsapp/webhook.
          </Banner>
        )}

        <Section title="Window">
          <List>
            <ListRow
              title={<StatusLabel tone={state.tone} label={state.label} />}
              subtitle={
                window.lastInbound
                  ? `Your last message ${formatRelative(window.lastInbound)}. Alerts outside the window go as the template.`
                  : 'Anaya can only write freely for 24 hours after your last message.'
              }
            />
          </List>
        </Section>

        {compact ? (
          <Select label="Show" items={directions} selectedKey={filters.direction ?? 'all'} onSelectionChange={pick} />
        ) : (
          <SegmentedControl
            label="Show"
            items={directions}
            selectedKey={filters.direction ?? 'all'}
            onSelectionChange={pick}
          />
        )}

        <Section title="Conversation" count={pagination.total || undefined}>
          {messages.length ? (
            <Stack gap="lg">
              <List>
                {messages.map((message) => {
                  const chip = statusChip(message.status);
                  const details = [formatRelative(message.sentAt ?? message.createdAt), detailLine(message)]
                    .filter(Boolean)
                    .join(' · ');
                  return (
                    <ListRow
                      key={message.id}
                      title={messageTitle(message)}
                      subtitle={
                        <Stack gap="xs">
                          {preview(message) ? <Text>{preview(message)}</Text> : null}
                          <Text variant="footnote" color="secondary">
                            {details}
                          </Text>
                        </Stack>
                      }
                      trailing={<StatusLabel tone={chip.tone} label={chip.label} />}
                      onPress={() => setOpen(message)}
                    />
                  );
                })}
              </List>
              {pages > 1 ? (
                <Row gap="sm" align="center">
                  <Button
                    variant="plain"
                    isDisabled={pagination.page <= 1}
                    onPress={() => go({ page: pagination.page - 1 })}
                  >
                    Newer
                  </Button>
                  <Text variant="footnote" color="secondary">{`Page ${pagination.page} of ${pages}`}</Text>
                  <Button
                    variant="plain"
                    isDisabled={pagination.page >= pages}
                    onPress={() => go({ page: pagination.page + 1 })}
                  >
                    Older
                  </Button>
                </Row>
              ) : null}
            </Stack>
          ) : (
            <Text color="secondary">
              {filters.direction ? 'Nothing here. Show all to see the whole conversation.' : 'No messages yet.'}
            </Text>
          )}
        </Section>
      </Stack>

      <Sheet
        size="md"
        isOpen={open !== null}
        onOpenChange={(isOpen) => !isOpen && setOpen(null)}
        title={open ? messageTitle(open) : 'Message'}
      >
        {open ? <MessageDetail message={open} /> : null}
      </Sheet>
    </Page>
  );
}

function MessageDetail({ message }: { message: WhatsAppMessage }) {
  const chip = statusChip(message.status);
  const detail = detailLine(message);
  const href = message.media ? noteHref(message.media) : null;
  return (
    <Stack gap="lg">
      {message.body ? (
        <Stack gap="sm">
          {message.body.split(/\n+/).map((line, index) => (
            <Text key={index} as="p">
              {line}
            </Text>
          ))}
        </Stack>
      ) : null}
      <Stack gap="xs">
        <StatusLabel tone={chip.tone} label={chip.label} />
        <Text variant="footnote" color="secondary">
          {message.sentAt ? `Sent ${formatDateTime(message.sentAt)}` : `Recorded ${formatDateTime(message.createdAt)}`}
          {message.statusAt && message.statusAt !== message.sentAt
            ? `, updated ${formatDateTime(message.statusAt)}`
            : ''}
        </Text>
        {detail ? (
          <Text variant="footnote" color="secondary">
            {detail}
          </Text>
        ) : null}
      </Stack>
      {href ? (
        <Row>
          <Link href={href}>Open in Notes</Link>
        </Row>
      ) : null}
    </Stack>
  );
}
