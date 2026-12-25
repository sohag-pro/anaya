import { router } from '@inertiajs/react';
import { Fragment, useState } from 'react';
import { Button, Card, CardHeader, Link, List, ListRow, Row, Stack, StatusLabel, Text } from '@anaya/ui';
import {
  canSave,
  cardState,
  modeChip,
  planItems,
  segments,
  sourceHref,
  type AssistantMessage,
  type PlanItem,
} from '@/domain/assistant';
import { formatRelative } from '@/lib/format';

const keep = { preserveScroll: true, preserveState: true } as const;

/** One turn of the conversation: the owner's words, or a reply with its sources and card actions. */
export function AssistantReply({ message }: { message: AssistantMessage }) {
  const [busy, setBusy] = useState<string | null>(null);
  const chip = modeChip(message);
  const items = planItems(message);
  const state = cardState(message);
  const owner = message.role === 'owner';

  const act = (action: string) =>
    router.post(
      `/assistant/messages/${message.id}/${action}`,
      {},
      {
        ...keep,
        onStart: () => setBusy(action),
        onFinish: () => setBusy(null),
      },
    );

  const when = [formatRelative(message.createdAt), message.channel === 'whatsapp' ? 'on WhatsApp' : null]
    .filter(Boolean)
    .join(' ');

  return (
    <Card as="article">
      <CardHeader title={owner ? 'You' : 'Assistant'} subtitle={when} level={3} />
      <Stack gap="md">
        {message.status === 'pending' ? (
          <Text color="secondary">Working on it…</Text>
        ) : items.length ? (
          <PlanList items={items} />
        ) : (
          <Body message={message} />
        )}
        {chip || state ? (
          <Row gap="md" wrap>
            {chip ? <StatusLabel {...chip} /> : null}
            {state ? (
              <Text variant="footnote" color="secondary">
                {state}
              </Text>
            ) : null}
          </Row>
        ) : null}
        {message.actions.length || canSave(message) ? (
          <Row gap="sm" wrap>
            {message.actions.map((action) => (
              <Button
                key={action.action}
                variant="tinted"
                size="sm"
                isPending={busy === action.action}
                isDisabled={busy !== null}
                onPress={() => act(action.action)}
              >
                {action.label}
              </Button>
            ))}
            {canSave(message) ? (
              <Button
                variant="plain"
                size="sm"
                isPending={busy === 'save'}
                isDisabled={busy !== null}
                onPress={() => act('save')}
              >
                Save to Notes
              </Button>
            ) : null}
          </Row>
        ) : null}
      </Stack>
    </Card>
  );
}

function Body({ message }: { message: AssistantMessage }) {
  const lines = message.body.split('\n');
  return (
    <Stack gap="sm">
      {lines.map((line, index) =>
        line.trim() === '' ? null : (
          <Text key={index} as="p">
            {segments(line, message.sources).map((segment, part) =>
              'source' in segment ? (
                <Link key={part} href={sourceHref(segment.source)}>
                  {segment.source.title}
                </Link>
              ) : (
                <Fragment key={part}>{segment.text}</Fragment>
              ),
            )}
          </Text>
        ),
      )}
    </Stack>
  );
}

function PlanList({ items }: { items: PlanItem[] }) {
  return (
    <List>
      {items.map((item) => (
        <ListRow
          key={item.taskId}
          title={`${item.start} to ${item.end} · ${item.rewriteTitle ?? item.title}`}
          subtitle={item.reason || undefined}
          trailing={
            item.action === 'drop_suggestion' ? (
              <StatusLabel tone="warning" label="Suggest dropping" />
            ) : item.newPriority ? (
              <StatusLabel tone="info" label={`Priority ${item.newPriority.toUpperCase()}`} />
            ) : undefined
          }
        />
      ))}
    </List>
  );
}
