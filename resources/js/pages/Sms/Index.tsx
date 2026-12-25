import { useEffect, useRef, useState } from 'react';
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
  SearchField,
  SegmentedControl,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Text,
  useShell,
} from '@anaya/ui';
import { classChip, classes, deviceLine, expenseHref, outcomeLine, preview, type SmsMessage } from '@/domain/sms';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  configured: boolean;
  messages: SmsMessage[];
  pagination: { page: number; perPage: number; total: number };
  filters: { class: string | null; q: string | null };
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true };

export default function SmsIndex() {
  useLive(['sms']);
  const { configured, messages, pagination, filters } = usePage<Props>().props;
  const [q, setQ] = useState(filters.q ?? '');
  const [open, setOpen] = useState<SmsMessage | null>(null);
  const first = useRef(true);
  const pages = Math.max(1, Math.ceil(pagination.total / pagination.perPage));
  const compact = useShell().densityComputed === 'compact';

  const go = (changes: Partial<{ class: string | null; q: string; page: number }>) => {
    const next = { class: filters.class, q, page: 1, ...changes };
    const params: Record<string, string> = {};
    if (next.class) params.class = next.class;
    if (next.q) params.q = next.q;
    if (next.page > 1) params.page = String(next.page);
    router.get('/sms', params, keep);
  };
  const shown = [{ id: 'all', label: 'All' }, ...classes];
  const pick = (key: string | number | null) => key !== null && go({ class: key === 'all' ? null : String(key) });

  // Search as the owner types, a beat after the last key.
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const timer = setTimeout(() => go({ q }), 400);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);

  const filtering = Boolean(filters.class || filters.q);

  return (
    <Page>
      <Head title="SMS" />
      <PageHeader title="SMS" subtitle={pagination.total === 1 ? '1 message' : `${pagination.total} messages`} />
      <Stack gap="section">
        {configured ? null : (
          <Banner tone="info">
            SMS forwarding is off. Set SMS_INGEST_TOKEN and point the gateway app on your phone at /api/sms/ingest.
          </Banner>
        )}
        <Stack gap="md">
          <SearchField
            variant="inline"
            aria-label="Search by sender"
            placeholder="Search by sender"
            value={q}
            onChange={setQ}
          />
          {compact ? (
            <Select label="Show" items={shown} selectedKey={filters.class ?? 'all'} onSelectionChange={pick} />
          ) : (
            <SegmentedControl
              label="Show"
              items={shown}
              selectedKey={filters.class ?? 'all'}
              onSelectionChange={pick}
            />
          )}
        </Stack>

        <Section title="Messages" count={pagination.total || undefined}>
          {messages.length ? (
            <Stack gap="lg">
              <List>
                {messages.map((message) => {
                  const chip = classChip(message.classification);
                  const details = [formatRelative(message.receivedAt), outcomeLine(message), deviceLine(message)]
                    .filter(Boolean)
                    .join(' · ');
                  return (
                    <ListRow
                      key={message.id}
                      title={message.sender ?? 'Unknown sender'}
                      subtitle={
                        <Stack gap="xs">
                          <Text>{preview(message.body)}</Text>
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
            <Stack gap="md">
              <Text color="secondary">
                {filtering ? 'Nothing matches. Try another sender, or show all.' : 'No messages yet.'}
              </Text>
              {filtering ? (
                <Row>
                  <Button
                    variant="tinted"
                    onPress={() => {
                      setQ('');
                      router.get('/sms', {}, keep);
                    }}
                  >
                    Clear
                  </Button>
                </Row>
              ) : null}
            </Stack>
          )}
        </Section>
      </Stack>

      <Sheet
        size="md"
        isOpen={open !== null}
        onOpenChange={(isOpen) => !isOpen && setOpen(null)}
        title={open?.sender ?? 'Message'}
      >
        {open ? <MessageDetail message={open} /> : null}
      </Sheet>
    </Page>
  );
}

function MessageDetail({ message }: { message: SmsMessage }) {
  const chip = classChip(message.classification);
  const outcome = outcomeLine(message);
  const device = deviceLine(message);
  return (
    <Stack gap="lg">
      <Stack gap="sm">
        {message.body.split(/\n+/).map((line, index) => (
          <Text key={index} as="p">
            {line}
          </Text>
        ))}
      </Stack>
      <Stack gap="xs">
        <StatusLabel tone={chip.tone} label={chip.label} />
        <Text variant="footnote" color="secondary">
          {`Received ${formatDateTime(message.receivedAt)}`}
          {message.sentAt ? `, sent ${formatDateTime(message.sentAt)}` : ''}
        </Text>
        {outcome ? (
          <Text variant="footnote" color="secondary">
            {outcome}
          </Text>
        ) : null}
        {device ? (
          <Text variant="footnote" color="secondary">
            {device}
          </Text>
        ) : null}
      </Stack>
      {message.outcome.expenseIds.length ? (
        <Row gap="md">
          {message.outcome.expenseIds.map((id) => (
            <Link key={id} href={expenseHref(id)}>
              {message.outcome.expenseIds.length === 1 ? 'Open in Money' : `Expense #${id}`}
            </Link>
          ))}
        </Row>
      ) : null}
    </Stack>
  );
}
