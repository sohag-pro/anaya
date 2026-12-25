import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, FormRow, List, ListRow, Page, PageHeader, Row, Sheet, Stack, Text } from '@anaya/ui';
import { formatRelative } from '@/lib/format';

interface Trashed {
  id: number;
  name: string;
  deletedAt: string;
}

interface Props {
  people: Trashed[];
  days: number;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function PeopleTrash() {
  const { people, days, status, error } = usePage<Props>().props;
  const [purging, setPurging] = useState<Trashed | null>(null);

  return (
    <Page width="readable">
      <Head title="Trash · People" />
      <PageHeader title="Trash" subtitle={`People here are deleted for good ${days} days after you trash them.`} />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {people.length ? (
          <List>
            {people.map((person) => (
              <ListRow
                key={person.id}
                title={person.name}
                subtitle={`Trashed ${formatRelative(person.deletedAt)}`}
                trailing={
                  <Row gap="sm">
                    <Button
                      size="sm"
                      variant="tinted"
                      onPress={() => router.post(`/people/${person.id}/restore`, {}, keep)}
                    >
                      Restore
                    </Button>
                    <Button size="sm" variant="plain" tone="critical" onPress={() => setPurging(person)}>
                      Delete
                    </Button>
                  </Row>
                }
              />
            ))}
          </List>
        ) : (
          <Text color="secondary">The trash is empty.</Text>
        )}
        <Row>
          <Button variant="plain" onPress={() => router.visit('/people')}>
            Back to People
          </Button>
        </Row>
      </Stack>
      <Sheet
        isOpen={purging !== null}
        onOpenChange={(open) => !open && setPurging(null)}
        title={purging ? `Delete ${purging.name} for good?` : 'Delete for good'}
      >
        <Stack gap="lg">
          <Text>Their details, dates, relationships and history go too. This can't be undone.</Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setPurging(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() =>
                purging && router.delete(`/people/${purging.id}/purge`, { ...keep, onFinish: () => setPurging(null) })
              }
            >
              Delete for good
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}
