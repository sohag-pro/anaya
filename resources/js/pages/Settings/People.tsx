import { useState, type FormEvent } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Page,
  PageHeader,
  Section,
  Sheet,
  Stack,
  Switch,
  Text,
  TextField,
} from '@anaya/ui';
import type { Group, RelationshipKind } from '@/domain/people';

interface Props {
  groups: Group[];
  types: RelationshipKind[];
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

type Removing = { kind: 'group'; item: Group } | { kind: 'type'; item: RelationshipKind };

export default function PeopleSettings() {
  const { groups, types, status, error } = usePage<Props>().props;
  const [removing, setRemoving] = useState<Removing | null>(null);

  return (
    <Page width="readable">
      <Head title="People · Settings" />
      <PageHeader title="People" subtitle="Groups to sort people into, and the kinds of relationship between them." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}

        <Section title="Groups" count={groups.length || undefined}>
          <Stack gap="md">
            {groups.length ? (
              <List>
                {groups.map((group) => (
                  <ListRow
                    key={group.id}
                    title={group.name}
                    trailing={
                      <Button
                        size="sm"
                        variant="plain"
                        tone="critical"
                        onPress={() => setRemoving({ kind: 'group', item: group })}
                      >
                        Remove
                      </Button>
                    }
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">No groups yet.</Text>
            )}
            <AddGroup />
          </Stack>
        </Section>

        <Section title="Relationships" count={types.length || undefined}>
          <Stack gap="md">
            <List>
              {types.map((type) => (
                <ListRow
                  key={type.id}
                  title={type.symmetric ? type.label : `${type.label} and ${type.inverseLabel.toLowerCase()}`}
                  subtitle={
                    type.symmetric
                      ? 'Same both ways'
                      : `One side is the ${type.label.toLowerCase()}, the other the ${type.inverseLabel.toLowerCase()}`
                  }
                  trailing={
                    <Button
                      size="sm"
                      variant="plain"
                      tone="critical"
                      onPress={() => setRemoving({ kind: 'type', item: type })}
                    >
                      Remove
                    </Button>
                  }
                />
              ))}
            </List>
            <AddType />
          </Stack>
        </Section>
      </Stack>

      <Sheet
        isOpen={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={removing ? `Remove ${removing.kind === 'group' ? removing.item.name : removing.item.label}?` : 'Remove'}
      >
        <Stack gap="lg">
          <Text>
            {removing?.kind === 'type'
              ? 'Every link of this kind between people goes too.'
              : 'The people in it stay; only the group goes.'}
          </Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setRemoving(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() => {
                if (!removing) return;
                const path = removing.kind === 'group' ? 'groups' : 'types';
                router.delete(`/settings/people/${path}/${removing.item.id}`, {
                  ...keep,
                  onFinish: () => setRemoving(null),
                });
              }}
            >
              Remove
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}

function AddGroup() {
  const errors = usePage<Props>().props.errors ?? {};
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    router.post(
      '/settings/people/groups',
      { name },
      { ...keep, onSuccess: () => setName(''), onFinish: () => setBusy(false) },
    );
  };
  return (
    <Form aria-label="Add a group" onSubmit={submit} validationErrors={errors}>
      <FormSection>
        <FormRow>
          <TextField
            label="New group"
            name="name"
            placeholder="Family, Book club"
            value={name}
            errorMessage={errors.name}
            onChange={setName}
          />
        </FormRow>
        <FormRow variant="actions">
          <Button type="submit" variant="tinted" isDisabled={!name.trim()} isPending={busy}>
            Add group
          </Button>
        </FormRow>
      </FormSection>
    </Form>
  );
}

function AddType() {
  const errors = usePage<Props>().props.errors ?? {};
  const [label, setLabel] = useState('');
  const [inverse, setInverse] = useState('');
  const [symmetric, setSymmetric] = useState(false);
  const [busy, setBusy] = useState(false);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    router.post(
      '/settings/people/types',
      { label, inverse_label: symmetric ? label : inverse, symmetric },
      {
        ...keep,
        onSuccess: () => {
          setLabel('');
          setInverse('');
          setSymmetric(false);
        },
        onFinish: () => setBusy(false),
      },
    );
  };
  return (
    <Form aria-label="Add a relationship" onSubmit={submit} validationErrors={errors}>
      <FormSection footer="For example Coach and Student. A same-both-ways kind, like Neighbour, needs one name.">
        <FormRow>
          <TextField
            label="Name"
            name="label"
            placeholder="Coach"
            value={label}
            errorMessage={errors.label}
            onChange={setLabel}
          />
        </FormRow>
        <FormRow>
          <Switch isSelected={symmetric} onChange={setSymmetric}>
            Same both ways
          </Switch>
        </FormRow>
        {symmetric ? null : (
          <FormRow>
            <TextField
              label="The other side"
              name="inverse_label"
              placeholder="Student"
              value={inverse}
              errorMessage={errors.inverse_label}
              onChange={setInverse}
            />
          </FormRow>
        )}
        <FormRow variant="actions">
          <Button
            type="submit"
            variant="tinted"
            isDisabled={!label.trim() || (!symmetric && !inverse.trim())}
            isPending={busy}
          >
            Add relationship
          </Button>
        </FormRow>
      </FormSection>
    </Form>
  );
}
