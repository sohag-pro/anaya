import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Card,
  CardHeader,
  Page,
  Row,
  PageHeader,
  SearchField,
  Select,
  Stack,
  Symbol,
  Text,
} from '@anaya/ui';
import {
  groupChoices,
  groupLabel,
  itemLine,
  itemSymbol,
  quickOptions,
  type InboxGroup,
  type InboxItem,
} from '@/domain/inbox';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { CampaignCard } from '@/patterns/CampaignCard';

interface Props {
  items: InboxItem[];
  total: number;
  counts: Partial<Record<InboxGroup, number>>;
  filter: InboxGroup;
  q: string;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true, replace: true } as const;

export default function InboxIndex() {
  useLive(['inbox']);
  const { items, total, counts, filter, q, status, error } = usePage<Props>().props;
  const visit = (next: { filter?: InboxGroup; q?: string }) => {
    const data = { filter: next.filter ?? filter, q: next.q ?? q };
    router.get('/inbox', { filter: data.filter === 'all' ? undefined : data.filter, q: data.q || undefined }, keep);
  };

  return (
    <Page width="readable">
      <Head title="Inbox" />
      <PageHeader title="Inbox" subtitle="Questions, approvals and reviews waiting on you, from every campaign." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Stack gap="lg">
          <Select
            label="Show"
            items={groupChoices(counts, total, filter)}
            selectedKey={filter}
            onSelectionChange={(key) => key !== null && visit({ filter: key as InboxGroup })}
          />
          <SearchField
            variant="inline"
            aria-label="Search the inbox"
            placeholder="Search the inbox"
            defaultValue={q}
            onSubmit={(value) => visit({ q: value })}
            onClear={() => visit({ q: '' })}
          />
        </Stack>
        {items.length ? (
          <Stack gap="md">
            {items.map((item) => (
              <Item key={item.id} item={item} />
            ))}
          </Stack>
        ) : (
          <Text color="secondary">
            {total
              ? `Nothing in ${groupLabel[filter].toLowerCase()} matches.`
              : 'Nothing waits on you. Campaigns ask here when they need you.'}
          </Text>
        )}
      </Stack>
    </Page>
  );
}

function Item({ item }: { item: InboxItem }) {
  const symbol = itemSymbol(item);
  const quick = quickOptions(item);
  const more = item.options.length > quick.length;
  const open = (
    <Button variant="plain" size="sm" icon="chevron-right" onPress={() => router.visit(item.href)}>
      {item.reviewId ? 'Open review' : 'Open campaign'}
    </Button>
  );
  if (!item.cardId) {
    return (
      <Card>
        <CardHeader
          title={item.title}
          subtitle={`${itemLine(item)} · ${formatRelative(item.createdAt)}`}
          actions={open}
          level={3}
        />
        <Row gap="sm" align="center">
          <Symbol icon={symbol.icon} hue={symbol.hue} />
          <Text color="secondary">{item.body}</Text>
        </Row>
      </Card>
    );
  }
  return (
    <CampaignCard
      cardId={item.cardId}
      title={item.title}
      subtitle={`${itemLine(item)} · ${formatRelative(item.createdAt)}`}
      body={item.body}
      options={item.options}
      recommended={item.recommended}
      isOpen
      actions={open}
      footer={
        more ? (
          <Text variant="footnote" color="secondary">
            Some answers ask for a few words.
          </Text>
        ) : null
      }
    />
  );
}
