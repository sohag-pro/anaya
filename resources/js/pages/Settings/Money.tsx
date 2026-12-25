import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Row,
  Section,
  Select,
  Sheet,
  Stack,
  Switch,
  Text,
  TextField,
} from '@anaya/ui';
import { majorText, type Category } from '@/domain/money';
import { formatMoney } from '@/lib/format';

interface SourceRow {
  id: number;
  issuer: string;
  mask: string;
  label: string | null;
  kind: string;
  display: string;
}

interface Rule {
  id: number;
  key: string;
  categoryId: number | null;
  category: string | null;
  tags: string[];
}

interface Props {
  categories: Category[];
  sources: SourceRow[];
  rules: Rule[];
  sourceKinds: { value: string; label: string }[];
  settings: { budget_alerts: boolean };
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

type Editing =
  { kind: 'category'; item: Category | null } | { kind: 'source'; item: SourceRow } | { kind: 'rule'; item: Rule };

export default function MoneySettings() {
  const { categories, sources, rules, settings, status, error } = usePage<Props>().props;
  const [editing, setEditing] = useState<Editing | null>(null);
  const active = categories.filter((category) => !category.archived);
  const archived = categories.filter((category) => category.archived);
  const close = () => setEditing(null);

  return (
    <Page width="readable">
      <Head title="Money · Settings" />
      <PageHeader title="Money" subtitle="Categories and their budgets, how you pay, and what each merchant is." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}

        <Section title="Alerts">
          <Switch
            isSelected={settings.budget_alerts}
            onChange={(value) => router.put('/settings/money', { budget_alerts: value }, keep)}
            description="A notification when a category reaches 80% and 100% of its monthly budget."
          >
            Budget alerts
          </Switch>
        </Section>

        <Section title="Categories" count={active.length}>
          <Stack gap="md">
            <List>
              {active.map((category, index) => (
                <ListRow
                  key={category.id}
                  title={category.name}
                  subtitle={[
                    category.budget ? `${formatMoney(category.budget)} a month` : 'No budget',
                    category.keywords.length ? category.keywords.join(', ') : null,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                  trailing={
                    <MenuTrigger>
                      <Button size="sm" variant="plain" icon="ellipsis" label={`More for ${category.name}`} />
                      <Menu>
                        <MenuItem
                          id="edit"
                          label="Edit"
                          onAction={() => setEditing({ kind: 'category', item: category })}
                        />
                        {index > 0 ? (
                          <MenuItem
                            id="up"
                            label="Move up"
                            onAction={() => router.post(`/settings/money/categories/${category.id}/move/up`, {}, keep)}
                          />
                        ) : null}
                        {index < active.length - 1 ? (
                          <MenuItem
                            id="down"
                            label="Move down"
                            onAction={() =>
                              router.post(`/settings/money/categories/${category.id}/move/down`, {}, keep)
                            }
                          />
                        ) : null}
                        <MenuItem
                          id="archive"
                          label="Archive"
                          destructive
                          onAction={() => router.post(`/settings/money/categories/${category.id}/archive`, {}, keep)}
                        />
                      </Menu>
                    </MenuTrigger>
                  }
                />
              ))}
            </List>
            <Row>
              <Button variant="tinted" icon="plus" onPress={() => setEditing({ kind: 'category', item: null })}>
                Add category
              </Button>
            </Row>
            {archived.length ? (
              <>
                <Text variant="subheadline" color="secondary">
                  Archived
                </Text>
                <List>
                  {archived.map((category) => (
                    <ListRow
                      key={category.id}
                      title={category.name}
                      trailing={
                        <Button
                          size="sm"
                          variant="plain"
                          onPress={() => router.post(`/settings/money/categories/${category.id}/archive`, {}, keep)}
                        >
                          Bring back
                        </Button>
                      }
                    />
                  ))}
                </List>
              </>
            ) : null}
          </Stack>
        </Section>

        <Section title="Paid with" count={sources.length}>
          <List>
            {sources.map((source) => (
              <ListRow
                key={source.id}
                title={source.display}
                subtitle={[source.issuer, source.mask, source.kind].filter(Boolean).join(' · ')}
                onPress={() => setEditing({ kind: 'source', item: source })}
              />
            ))}
          </List>
        </Section>

        <Section title="Merchants" count={rules.length || undefined}>
          {rules.length ? (
            <List>
              {rules.map((rule) => (
                <ListRow
                  key={rule.id}
                  title={rule.key}
                  subtitle={[rule.category ?? 'No category', rule.tags.map((tag) => `#${tag}`).join(' ') || null]
                    .filter(Boolean)
                    .join(' · ')}
                  onPress={() => setEditing({ kind: 'rule', item: rule })}
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">
              When you choose a category for a merchant, Money remembers it here and places the next spend there alone.
            </Text>
          )}
        </Section>
      </Stack>

      <Sheet
        isOpen={editing !== null}
        onOpenChange={(isOpen) => !isOpen && close()}
        title={
          editing?.kind === 'category'
            ? editing.item
              ? `Edit ${editing.item.name}`
              : 'Add a category'
            : editing?.kind === 'source'
              ? 'Payment source'
              : editing?.kind === 'rule'
                ? editing.item.key
                : ''
        }
      >
        {editing?.kind === 'category' ? <CategoryForm category={editing.item} onDone={close} /> : null}
        {editing?.kind === 'source' ? <SourceForm source={editing.item} onDone={close} /> : null}
        {editing?.kind === 'rule' ? <RuleForm rule={editing.item} onDone={close} /> : null}
      </Sheet>
    </Page>
  );
}

function Actions({ busy, onDone, extra }: { busy: boolean; onDone: () => void; extra?: React.ReactNode }) {
  return (
    <Row gap="sm" wrap>
      <Button type="submit" variant="primary" isDisabled={busy}>
        Save
      </Button>
      <Button variant="secondary" onPress={onDone}>
        Cancel
      </Button>
      {extra}
    </Row>
  );
}

function CategoryForm({ category, onDone }: { category: Category | null; onDone: () => void }) {
  const errors = usePage<Props>().props.errors ?? {};
  const [name, setName] = useState(category?.name ?? '');
  const [budget, setBudget] = useState(majorText(category?.budget ?? null));
  const [keywords, setKeywords] = useState(category?.keywords.join(', ') ?? '');
  const [busy, setBusy] = useState(false);
  const submit = () => {
    setBusy(true);
    const data = {
      name,
      budget,
      keywords: keywords
        .split(',')
        .map((word) => word.trim())
        .filter(Boolean),
    };
    const options = { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) };
    if (category) router.put(`/settings/money/categories/${category.id}`, data, options);
    else router.post('/settings/money/categories', data, options);
  };
  return (
    <Form
      aria-label="Category"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <TextField label="Name" name="name" value={name} onChange={setName} isRequired maxLength={60} />
        </FormRow>
        <FormRow>
          <TextField
            label="Monthly budget (BDT)"
            name="budget"
            value={budget}
            onChange={setBudget}
            inputMode="decimal"
            description="Leave it empty for no budget."
          />
        </FormRow>
        <FormRow>
          <TextField
            label="Keywords"
            name="keywords"
            value={keywords}
            onChange={setKeywords}
            description="Words in a merchant name that place a spend here, separated by commas."
          />
        </FormRow>
        <Actions busy={busy || name.trim() === ''} onDone={onDone} />
      </Stack>
    </Form>
  );
}

function SourceForm({ source, onDone }: { source: SourceRow; onDone: () => void }) {
  const { sourceKinds, errors = {} } = usePage<Props>().props;
  const [label, setLabel] = useState(source.label ?? '');
  const [kind, setKind] = useState(source.kind);
  const [busy, setBusy] = useState(false);
  return (
    <Form
      aria-label="Payment source"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        router.put(
          `/settings/money/sources/${source.id}`,
          { label, kind },
          { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) },
        );
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <TextField
            label="Name"
            name="label"
            value={label}
            onChange={setLabel}
            maxLength={60}
            placeholder={`${source.issuer} ${source.mask}`.trim()}
          />
        </FormRow>
        <FormRow>
          <Select
            label="Kind"
            name="kind"
            items={sourceKinds.map((k) => ({ id: k.value, label: k.label }))}
            selectedKey={kind}
            onSelectionChange={(key) => key && setKind(String(key))}
          />
        </FormRow>
        <Actions busy={busy} onDone={onDone} />
      </Stack>
    </Form>
  );
}

function RuleForm({ rule, onDone }: { rule: Rule; onDone: () => void }) {
  const { categories, errors = {} } = usePage<Props>().props;
  const [category, setCategory] = useState(rule.categoryId ? String(rule.categoryId) : '');
  const [tags, setTags] = useState(rule.tags.join(', '));
  const [busy, setBusy] = useState(false);
  const options = { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) };
  return (
    <Form
      aria-label="Merchant rule"
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        setBusy(true);
        router.put(
          `/settings/money/rules/${rule.id}`,
          {
            category_id: category ? Number(category) : null,
            tags: tags
              .split(/[,\s]+/)
              .map((tag) => tag.trim())
              .filter(Boolean),
          },
          options,
        );
      }}
    >
      <Stack gap="lg">
        <FormRow>
          <Select
            label="Category"
            name="category_id"
            placeholder="No category"
            items={categories.filter((c) => !c.archived).map((c) => ({ id: String(c.id), label: c.name }))}
            selectedKey={category || null}
            onSelectionChange={(key) => setCategory(key ? String(key) : '')}
          />
        </FormRow>
        <FormRow>
          <TextField label="Tags" name="tags" value={tags} onChange={setTags} description="Separate with commas." />
        </FormRow>
        <Actions
          busy={busy}
          onDone={onDone}
          extra={
            <Button
              variant="plain"
              tone="critical"
              isDisabled={busy}
              onPress={() => router.delete(`/settings/money/rules/${rule.id}`, options)}
            >
              Forget merchant
            </Button>
          }
        />
      </Stack>
    </Form>
  );
}
