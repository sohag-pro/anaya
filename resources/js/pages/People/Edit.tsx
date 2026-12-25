import { useState, type FormEvent, type ReactNode } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  FormSection,
  NumberField,
  Page,
  PageHeader,
  Row,
  Section,
  Select,
  Stack,
  Switch,
  Text,
  TextArea,
  TextField,
} from '@anaya/ui';
import type {
  Address,
  Channel,
  Details,
  Field,
  Group,
  PersonDateValue,
  PersonValue,
  RelationshipKind,
} from '@/domain/people';

interface Kind {
  value: string;
  label: string;
}

interface Props {
  person: PersonValue | null;
  details: Details;
  groups: Group[];
  types: RelationshipKind[];
  channelKinds: Kind[];
  dateKinds: Kind[];
  cadencePresets: number[];
  errors?: Record<string, string>;
  [key: string]: unknown;
}

interface Draft {
  display_name: string;
  first_name: string;
  last_name: string;
  nickname: string;
  organization: string;
  job_title: string;
  bio: string;
  relationship_type_id: number | null;
  contact_every_days: number | null;
  channels: Channel[];
  addresses: Address[];
  dates: PersonDateValue[];
  fields: Field[];
  groups: number[];
}

const months = Array.from({ length: 12 }, (_, index) => ({
  id: String(index + 1),
  label: new Intl.DateTimeFormat(undefined, { month: 'long', timeZone: 'UTC' }).format(
    new Date(Date.UTC(2000, index, 1)),
  ),
}));

function cadenceItems(presets: number[]) {
  const name = (days: number) =>
    days === 7 ? 'Every week' : days % 7 === 0 && days >= 14 ? `Every ${days / 7} weeks` : `Every ${days} days`;
  return [{ id: 'none', label: 'No rhythm' }, ...presets.map((days) => ({ id: String(days), label: name(days) }))];
}

function draftOf(person: PersonValue | null, details: Details): Draft {
  return {
    display_name: person?.displayName ?? '',
    first_name: person?.firstName ?? '',
    last_name: person?.lastName ?? '',
    nickname: person?.nickname ?? '',
    organization: person?.organization ?? '',
    job_title: person?.jobTitle ?? '',
    bio: person?.bio ?? '',
    relationship_type_id: person?.relationshipTypeId ?? null,
    contact_every_days: person?.contactEveryDays ?? null,
    channels: details.channels,
    addresses: details.addresses,
    dates: details.dates,
    fields: details.fields,
    groups: details.groups,
  };
}

function payload(draft: Draft) {
  return {
    ...draft,
    channels: draft.channels.map((channel) => ({
      kind: channel.kind,
      label: channel.label,
      value: channel.value,
      is_primary: channel.isPrimary,
    })),
    addresses: draft.addresses.map((address) => ({
      label: address.label,
      line1: address.line1,
      line2: address.line2,
      city: address.city,
      region: address.region,
      postal_code: address.postalCode,
      country_code: address.countryCode,
    })),
    dates: draft.dates.map((date) => ({
      kind: date.kind,
      title: date.title,
      month: date.month,
      day: date.day,
      year: date.year,
      remind: date.remind,
      lead_days: date.leadDays,
    })),
    fields: draft.fields.map((field) => ({ label: field.label, value: field.value })),
  };
}

export default function PeopleEdit() {
  const {
    person,
    details,
    groups,
    types,
    channelKinds,
    dateKinds,
    cadencePresets,
    errors = {},
  } = usePage<Props>().props;
  const [draft, setDraft] = useState<Draft>(() => draftOf(person, details));
  const [saving, setSaving] = useState(false);
  const title = person ? `Edit ${person.displayName}` : 'New person';
  const back = person ? `/people/${person.id}` : '/people';

  const set = <K extends keyof Draft>(key: K, value: Draft[K]) => setDraft((current) => ({ ...current, [key]: value }));
  const setItem = <K extends 'channels' | 'addresses' | 'dates' | 'fields'>(
    key: K,
    index: number,
    patch: Partial<Draft[K][number]>,
  ) =>
    setDraft((current) => ({
      ...current,
      [key]: (current[key] as Draft[K][number][]).map((item, at) => (at === index ? { ...item, ...patch } : item)),
    }));
  const drop = (key: 'channels' | 'addresses' | 'dates' | 'fields', index: number) =>
    setDraft((current) => ({ ...current, [key]: current[key].filter((_, at) => at !== index) }));

  const submit = (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    const options = { preserveScroll: true, onFinish: () => setSaving(false) };
    if (person) router.put(`/people/${person.id}`, payload(draft), options);
    else router.post('/people', payload(draft), options);
  };

  const err = (key: string) => errors[key];
  const hasErrors = Object.keys(errors).length > 0;

  return (
    <Page width="readable">
      <Head title={title} />
      <PageHeader title={title} />
      <Form aria-label={title} onSubmit={submit} validationErrors={errors}>
        <Stack gap="section">
          {hasErrors ? <Banner tone="critical">Some fields need a look. They are marked below.</Banner> : null}

          <FormSection>
            <FormRow>
              <TextField
                label="Name"
                name="display_name"
                isRequired
                autoFocus={!person}
                description="How they show across Anaya."
                value={draft.display_name}
                errorMessage={err('display_name')}
                onChange={(value) => set('display_name', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="First name"
                name="first_name"
                value={draft.first_name}
                onChange={(value) => set('first_name', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="Last name"
                name="last_name"
                value={draft.last_name}
                onChange={(value) => set('last_name', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="Nickname"
                name="nickname"
                value={draft.nickname}
                onChange={(value) => set('nickname', value)}
              />
            </FormRow>
          </FormSection>

          <FormSection title="Work">
            <FormRow>
              <TextField
                label="Job title"
                name="job_title"
                value={draft.job_title}
                onChange={(value) => set('job_title', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="Organization"
                name="organization"
                value={draft.organization}
                onChange={(value) => set('organization', value)}
              />
            </FormRow>
          </FormSection>

          <FormSection
            title="Keeping in touch"
            footer="When a check-in is overdue, a task reminds you at 18:00. Logging contact or finishing the task resets the clock."
          >
            <FormRow>
              <Select
                label="Relationship to you"
                name="relationship_type_id"
                items={[
                  { id: 'none', label: 'Not set' },
                  ...types.map((type) => ({ id: String(type.id), label: type.label })),
                ]}
                selectedKey={draft.relationship_type_id ? String(draft.relationship_type_id) : 'none'}
                onSelectionChange={(key) => set('relationship_type_id', key && key !== 'none' ? Number(key) : null)}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Check in"
                name="contact_every_days"
                items={cadenceItems(
                  draft.contact_every_days && !cadencePresets.includes(draft.contact_every_days)
                    ? [...cadencePresets, draft.contact_every_days].sort((a, b) => a - b)
                    : cadencePresets,
                )}
                selectedKey={draft.contact_every_days ? String(draft.contact_every_days) : 'none'}
                errorMessage={err('contact_every_days')}
                onSelectionChange={(key) => set('contact_every_days', key && key !== 'none' ? Number(key) : null)}
              />
            </FormRow>
          </FormSection>

          <ListSection
            title="Contact"
            empty="No email, phone or links yet."
            add="Add a way to reach them"
            onAdd={() =>
              set('channels', [
                ...draft.channels,
                { kind: 'email', label: null, value: '', isPrimary: draft.channels.length === 0 },
              ])
            }
          >
            {draft.channels.map((channel, index) => (
              <FormSection key={index}>
                <FormRow>
                  <Select
                    label="Kind"
                    name={`channels.${index}.kind`}
                    items={channelKinds.map((kind) => ({ id: kind.value, label: kind.label }))}
                    selectedKey={channel.kind}
                    errorMessage={err(`channels.${index}.kind`)}
                    onSelectionChange={(key) => key && setItem('channels', index, { kind: String(key) })}
                  />
                </FormRow>
                <FormRow>
                  <TextField
                    label={
                      channel.kind === 'email' ? 'Address' : channel.kind === 'phone' ? 'Number' : 'Handle or link'
                    }
                    name={`channels.${index}.value`}
                    isRequired
                    value={channel.value}
                    errorMessage={err(`channels.${index}.value`)}
                    onChange={(value) => setItem('channels', index, { value })}
                  />
                </FormRow>
                <FormRow>
                  <TextField
                    label="Label"
                    name={`channels.${index}.label`}
                    placeholder="Work, home"
                    value={channel.label ?? ''}
                    onChange={(label) => setItem('channels', index, { label: label || null })}
                  />
                </FormRow>
                <FormRow>
                  <Switch
                    isSelected={channel.isPrimary}
                    onChange={(isPrimary) =>
                      set(
                        'channels',
                        draft.channels.map((other, at) =>
                          at === index
                            ? { ...other, isPrimary }
                            : other.kind === channel.kind && isPrimary
                              ? { ...other, isPrimary: false }
                              : other,
                        ),
                      )
                    }
                  >
                    Main{' '}
                    {channel.kind === 'phone' ? 'number' : channel.kind === 'email' ? 'address' : 'one of this kind'}
                  </Switch>
                </FormRow>
                <FormRow variant="actions">
                  <Button variant="plain" tone="critical" onPress={() => drop('channels', index)}>
                    Remove
                  </Button>
                </FormRow>
              </FormSection>
            ))}
          </ListSection>

          <ListSection
            title="Dates"
            empty="No birthdays or anniversaries yet."
            add="Add a date"
            onAdd={() =>
              set('dates', [
                ...draft.dates,
                {
                  kind: draft.dates.some((date) => date.kind === 'birthday') ? 'anniversary' : 'birthday',
                  title: null,
                  month: 1,
                  day: 1,
                  year: null,
                  remind: true,
                  leadDays: 7,
                },
              ])
            }
          >
            {draft.dates.map((date, index) => (
              <FormSection
                key={index}
                footer={date.remind ? `A reminder task opens ${date.leadDays} days before.` : undefined}
              >
                <FormRow>
                  <Select
                    label="Kind"
                    name={`dates.${index}.kind`}
                    items={dateKinds.map((kind) => ({ id: kind.value, label: kind.label }))}
                    selectedKey={date.kind}
                    errorMessage={err(`dates.${index}.kind`)}
                    onSelectionChange={(key) => key && setItem('dates', index, { kind: String(key) })}
                  />
                </FormRow>
                {date.kind === 'custom' ? (
                  <FormRow>
                    <TextField
                      label="What it is"
                      name={`dates.${index}.title`}
                      isRequired
                      value={date.title ?? ''}
                      errorMessage={err(`dates.${index}.title`)}
                      onChange={(title) => setItem('dates', index, { title: title || null })}
                    />
                  </FormRow>
                ) : null}
                <FormRow>
                  <Select
                    label="Month"
                    name={`dates.${index}.month`}
                    items={months}
                    selectedKey={String(date.month)}
                    onSelectionChange={(key) => key && setItem('dates', index, { month: Number(key) })}
                  />
                </FormRow>
                <FormRow>
                  <NumberField
                    label="Day"
                    name={`dates.${index}.day`}
                    minValue={1}
                    maxValue={31}
                    value={date.day}
                    errorMessage={err(`dates.${index}.day`)}
                    onChange={(day) => Number.isFinite(day) && setItem('dates', index, { day })}
                  />
                </FormRow>
                <FormRow>
                  <NumberField
                    label="Year"
                    name={`dates.${index}.year`}
                    description="Optional. With a year, the reminder says which one it is."
                    minValue={1900}
                    maxValue={2100}
                    formatOptions={{ useGrouping: false }}
                    value={date.year ?? Number.NaN}
                    errorMessage={err(`dates.${index}.year`)}
                    onChange={(year) => setItem('dates', index, { year: Number.isFinite(year) ? year : null })}
                  />
                </FormRow>
                <FormRow>
                  <Switch isSelected={date.remind} onChange={(remind) => setItem('dates', index, { remind })}>
                    Remind me
                  </Switch>
                </FormRow>
                {date.remind ? (
                  <FormRow>
                    <NumberField
                      label="Days before"
                      name={`dates.${index}.lead_days`}
                      minValue={0}
                      maxValue={60}
                      value={date.leadDays}
                      errorMessage={err(`dates.${index}.lead_days`)}
                      onChange={(leadDays) => Number.isFinite(leadDays) && setItem('dates', index, { leadDays })}
                    />
                  </FormRow>
                ) : null}
                <FormRow variant="actions">
                  <Button variant="plain" tone="critical" onPress={() => drop('dates', index)}>
                    Remove
                  </Button>
                </FormRow>
              </FormSection>
            ))}
          </ListSection>

          <ListSection
            title="Addresses"
            empty="No addresses yet."
            add="Add an address"
            onAdd={() =>
              set('addresses', [
                ...draft.addresses,
                {
                  label: null,
                  line1: null,
                  line2: null,
                  city: null,
                  region: null,
                  postalCode: null,
                  countryCode: null,
                },
              ])
            }
          >
            {draft.addresses.map((address, index) => {
              const text = (
                key: keyof Address,
                label: string,
                extra: { placeholder?: string; maxLength?: number } = {},
              ) => (
                <FormRow>
                  <TextField
                    label={label}
                    name={`addresses.${index}.${key}`}
                    {...extra}
                    value={(address[key] as string | null) ?? ''}
                    errorMessage={err(`addresses.${index}.${key}`)}
                    onChange={(value) => setItem('addresses', index, { [key]: value || null })}
                  />
                </FormRow>
              );
              return (
                <FormSection key={index}>
                  {text('label', 'Label', { placeholder: 'Home, work' })}
                  {text('line1', 'Street')}
                  {text('line2', 'Apartment, floor')}
                  {text('city', 'City')}
                  {text('region', 'Region')}
                  {text('postalCode', 'Postal code')}
                  {text('countryCode', 'Country code', { placeholder: 'GB', maxLength: 2 })}
                  <FormRow variant="actions">
                    <Button variant="plain" tone="critical" onPress={() => drop('addresses', index)}>
                      Remove
                    </Button>
                  </FormRow>
                </FormSection>
              );
            })}
          </ListSection>

          <ListSection
            title="Other details"
            empty="Anything else worth remembering: a shirt size, a favourite dish, kids' names."
            add="Add a detail"
            onAdd={() => set('fields', [...draft.fields, { label: '', value: '' }])}
          >
            {draft.fields.map((field, index) => (
              <FormSection key={index}>
                <FormRow>
                  <TextField
                    label="Label"
                    name={`fields.${index}.label`}
                    isRequired
                    value={field.label}
                    errorMessage={err(`fields.${index}.label`)}
                    onChange={(label) => setItem('fields', index, { label })}
                  />
                </FormRow>
                <FormRow>
                  <TextField
                    label="Value"
                    name={`fields.${index}.value`}
                    isRequired
                    value={field.value}
                    errorMessage={err(`fields.${index}.value`)}
                    onChange={(value) => setItem('fields', index, { value })}
                  />
                </FormRow>
                <FormRow variant="actions">
                  <Button variant="plain" tone="critical" onPress={() => drop('fields', index)}>
                    Remove
                  </Button>
                </FormRow>
              </FormSection>
            ))}
          </ListSection>

          <FormSection
            title="Groups"
            footer={groups.length ? undefined : 'Add groups in Settings, then sort people into them.'}
          >
            {groups.length ? (
              groups.map((group) => (
                <FormRow key={group.id}>
                  <Checkbox
                    isSelected={draft.groups.includes(group.id)}
                    onChange={(on) =>
                      set('groups', on ? [...draft.groups, group.id] : draft.groups.filter((id) => id !== group.id))
                    }
                  >
                    {group.name}
                  </Checkbox>
                </FormRow>
              ))
            ) : (
              <FormRow>
                <Text color="secondary">No groups yet.</Text>
              </FormRow>
            )}
          </FormSection>

          <FormSection title="Notes">
            <FormRow>
              <TextArea
                label="About them"
                name="bio"
                rows={5}
                value={draft.bio}
                errorMessage={err('bio')}
                onChange={(value) => set('bio', value)}
              />
            </FormRow>
          </FormSection>

          <FormRow variant="actions">
            <Button variant="plain" onPress={() => router.visit(back)}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={saving}>
              {person ? 'Save' : 'Add person'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Page>
  );
}

function ListSection({
  title,
  empty,
  add,
  onAdd,
  children,
}: {
  title: string;
  empty: string;
  add: string;
  onAdd(): void;
  children: ReactNode[];
}) {
  return (
    <Section title={title}>
      <Stack gap="md">
        {children.length ? children : <Text color="secondary">{empty}</Text>}
        <Row>
          <Button variant="tinted" icon="plus" onPress={onAdd}>
            {add}
          </Button>
        </Row>
      </Stack>
    </Section>
  );
}
