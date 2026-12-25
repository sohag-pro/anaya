import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import { parseDate, type CalendarDate } from '@internationalized/date';
import {
  Badge,
  Banner,
  Button,
  DateTimeField,
  Dot,
  Form,
  FormRow,
  Grid,
  Link,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Meter,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  Switch,
  Symbol,
  Text,
  TextArea,
  TextField,
  Tile,
  useShell,
} from '@anaya/ui';
import {
  amountLine,
  blocker,
  budgetLine,
  budgetTone,
  changeLine,
  majorText,
  reasonLabel,
  type Budget,
  type Category,
  type Expense,
  type Source,
  type Summary,
} from '@/domain/money';
import { formatDate, formatMoney } from '@/lib/format';

interface Option {
  value: string;
  label: string;
}

interface Filters {
  period: string;
  from: string | null;
  to: string | null;
  category: number[];
  tag: string[];
  source: number[];
  origin: string | null;
  min: string | null;
  max: string | null;
  q: string | null;
  discarded: boolean;
  count: number;
}

interface Breakdown {
  total: number;
  count: number;
  rateNeeded: number;
  categories: { id: number | null; name: string; total: number; count: number }[];
  merchants: { merchant: string; total: number; count: number }[];
}

interface Props {
  today: string;
  summary: Summary;
  budgets: Budget[];
  pending: Expense[];
  expenses: Expense[];
  pagination: { page: number; perPage: number; total: number };
  breakdown: Breakdown;
  filters: Filters;
  focus: number | null;
  categories: Category[];
  sources: Source[];
  tags: string[];
  kinds: Option[];
  origins: Option[];
  reasons: Option[];
  status: string | null;
  error: string | null;
  errors?: Record<string, string>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

const periods = [
  { id: 'month', label: 'This month' },
  { id: 'last_month', label: 'Last month' },
  { id: '90d', label: '90 days' },
  { id: 'year', label: 'This year' },
  { id: 'custom', label: 'Custom' },
];

type Query = Record<string, string | number | boolean | undefined>;

function query(filters: Filters): Query {
  return {
    period: filters.period === 'month' ? undefined : filters.period,
    from: filters.period === 'custom' ? (filters.from ?? undefined) : undefined,
    to: filters.period === 'custom' ? (filters.to ?? undefined) : undefined,
    category: filters.category.join(',') || undefined,
    tag: filters.tag.join(',') || undefined,
    source: filters.source.join(',') || undefined,
    origin: filters.origin ?? undefined,
    min: filters.min ?? undefined,
    max: filters.max ?? undefined,
    q: filters.q ?? undefined,
    discarded: filters.discarded || undefined,
  };
}

export default function MoneyIndex() {
  const props = usePage<Props>().props;
  const { summary, budgets, pending, expenses, pagination, breakdown, filters, status, error } = props;
  const [editing, setEditing] = useState<Expense | 'new' | null>(null);
  usePoll(20_000, { only: ['pending', 'summary'] });

  const go = (changes: Query) => {
    const next = { ...query(filters), ...changes };
    const clean = Object.fromEntries(Object.entries(next).filter(([, value]) => value !== undefined && value !== ''));
    router.get('/money', clean, { ...keep, replace: true });
  };
  const exportUrl = `/money/export.csv?${new URLSearchParams(
    Object.entries(query(filters))
      .filter(([, value]) => value !== undefined)
      .map(([key, value]) => [key, String(value)]),
  ).toString()}`;

  return (
    <Page>
      <Head title="Money" />
      <PageHeader
        title="Money"
        subtitle="Where the money goes, against each month's budget."
        actions={
          <Row gap="sm" align="center">
            <Button variant="primary" icon="plus" onPress={() => setEditing('new')}>
              Add expense
            </Button>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label="More for Money" />
              <Menu>
                <MenuItem
                  id="export"
                  label="Export CSV"
                  icon="transfer"
                  onAction={() => (window.location.href = exportUrl)}
                />
                <MenuItem
                  id="settings"
                  label="Categories and budgets"
                  icon="settings"
                  onAction={() => router.visit('/settings/money')}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Strip summary={summary} />
        {pending.length ? <Waiting pending={pending} categories={props.categories} onEdit={setEditing} /> : null}
        {budgets.length ? <Budgets budgets={budgets} onPick={(id) => go({ category: String(id) })} /> : null}
        <Section title="Ledger">
          <Stack gap="lg">
            <FilterBar filters={filters} categories={props.categories} sources={props.sources} go={go} />
            <Ledger expenses={expenses} pagination={pagination} filters={filters} go={go} onEdit={setEditing} />
          </Stack>
        </Section>
        <BreakdownSection breakdown={breakdown} onPick={(id) => id !== null && go({ category: String(id) })} />
      </Stack>

      <Sheet
        size="md"
        isOpen={editing !== null}
        onOpenChange={(isOpen) => !isOpen && setEditing(null)}
        title={editing === 'new' ? 'Add an expense' : editing ? `Expense #${editing.id}` : ''}
      >
        {editing !== null ? (
          <ExpenseForm expense={editing === 'new' ? null : editing} onDone={() => setEditing(null)} />
        ) : null}
      </Sheet>
    </Page>
  );
}

function Strip({ summary }: { summary: Summary }) {
  const compact = useShell().densityComputed === 'compact';
  return (
    <Grid min={compact ? 'sm' : 'md'}>
      <Tile
        symbol={<Symbol icon="money" hue="mint" />}
        label="Spent this month"
        value={formatMoney(summary.month)}
        detail={changeLine(summary) || undefined}
      />
      <Tile symbol={<Symbol icon="calendar" hue="blue" />} label="Today" value={formatMoney(summary.today)} />
      <Tile
        symbol={<Symbol icon="inbox" hue="orange" />}
        label="Waiting"
        value={String(summary.pending)}
        status={summary.pending ? <Dot tone="warning" label="Waiting to be logged" /> : undefined}
        detail={summary.pending ? 'Expenses to check and log' : 'Nothing to check'}
      />
      {summary.rateNeeded ? (
        <Tile
          symbol={<Symbol icon="warning" hue="red" />}
          label="Need a BDT amount"
          value={String(summary.rateNeeded)}
          detail="Left out of totals until edited"
        />
      ) : null}
      <Tile
        symbol={<Symbol icon="overview" hue="purple" />}
        label="Top category"
        value={summary.top ? summary.top.name : 'None yet'}
        detail={summary.top ? formatMoney(summary.top.total) : undefined}
      />
    </Grid>
  );
}

function Waiting({
  pending,
  categories,
  onEdit,
}: {
  pending: Expense[];
  categories: Category[];
  onEdit: (expense: Expense) => void;
}) {
  const [shown, setShown] = useState(8);
  const ready = pending.filter((expense) => blocker(expense) === null).length;
  const items = categories.map((category) => ({ id: String(category.id), label: category.name }));
  return (
    <Section title="Waiting to be logged" count={pending.length}>
      <Stack gap="md">
        <List>
          {pending.slice(0, shown).map((expense) => {
            const stop = blocker(expense);
            const suggested = expense.suggestions
              .map((id) => categories.find((category) => category.id === id))
              .filter((category): category is Category => Boolean(category));
            return (
              <ListRow
                key={expense.id}
                leading={<Symbol icon="money" hue="mint" />}
                title={`${expense.merchant ?? 'Unknown merchant'} · ${amountLine(expense)}`}
                subtitle={[formatDate(expense.spentOn), expense.source?.label, expense.category?.name ?? null, stop]
                  .filter(Boolean)
                  .join(' · ')}
                trailing={
                  <Row gap="xs" align="center">
                    {expense.possibleDuplicateOf !== null ? (
                      <>
                        <Button
                          size="sm"
                          variant="tinted"
                          onPress={() => router.post(`/money/${expense.id}/merge`, {}, keep)}
                        >
                          Merge
                        </Button>
                        <Button
                          size="sm"
                          variant="plain"
                          onPress={() => router.post(`/money/${expense.id}/separate`, {}, keep)}
                        >
                          Keep both
                        </Button>
                      </>
                    ) : expense.category ? (
                      <Button
                        size="sm"
                        variant="tinted"
                        onPress={() => router.post(`/money/${expense.id}/log`, {}, keep)}
                      >
                        Log
                      </Button>
                    ) : (
                      <Select
                        label="Category"
                        placeholder="Pick a category"
                        items={[
                          ...suggested.map((category) => ({
                            id: String(category.id),
                            label: category.name,
                            description: 'Suggested',
                          })),
                          ...items.filter((item) => !suggested.some((category) => String(category.id) === item.id)),
                        ]}
                        selectedKey={null}
                        onSelectionChange={(key) =>
                          key !== null && router.post(`/money/${expense.id}/log`, { category_id: Number(key) }, keep)
                        }
                      />
                    )}
                    <MenuTrigger>
                      <Button size="sm" variant="plain" icon="ellipsis" label={`More for expense #${expense.id}`} />
                      <Menu>
                        <MenuItem id="edit" label="Edit" onAction={() => onEdit(expense)} />
                        {expense.kind === 'withdrawal' ? (
                          <MenuItem
                            id="self"
                            label="Moved to my own account"
                            onAction={() =>
                              router.post(`/money/${expense.id}/discard`, { reason: 'self_transfer' }, keep)
                            }
                          />
                        ) : null}
                        {expense.kind === 'withdrawal' ? (
                          <MenuItem
                            id="cash"
                            label="Cash to spend later"
                            onAction={() => router.post(`/money/${expense.id}/discard`, { reason: 'cash' }, keep)}
                          />
                        ) : null}
                        <MenuItem
                          id="discard"
                          label="Not an expense"
                          destructive
                          onAction={() => router.post(`/money/${expense.id}/discard`, { reason: 'not_expense' }, keep)}
                        />
                      </Menu>
                    </MenuTrigger>
                  </Row>
                }
              />
            );
          })}
        </List>
        <Row gap="sm" wrap align="center">
          {ready > 1 ? (
            <Button variant="tinted" onPress={() => router.post('/money/log-ready', {}, keep)}>
              {`Log ${ready} ready`}
            </Button>
          ) : null}
          {pending.length > shown ? (
            <Button variant="plain" onPress={() => setShown(shown + 20)}>
              Show more
            </Button>
          ) : null}
        </Row>
      </Stack>
    </Section>
  );
}

function Budgets({ budgets, onPick }: { budgets: Budget[]; onPick: (id: number) => void }) {
  return (
    <Section title="Budgets this month">
      <List>
        {budgets.map((budget) => (
          <ListRow
            key={budget.categoryId}
            title={budget.name}
            subtitle={
              <Stack gap="xs">
                <Meter
                  label={`${budget.name} budget`}
                  max={budget.budget}
                  segments={[
                    { label: 'Spent', value: Math.min(budget.spent, budget.budget), tone: budgetTone[budget.state] },
                  ]}
                />
                <Text variant="footnote" color="secondary">
                  {budgetLine(budget)}
                </Text>
              </Stack>
            }
            trailing={
              <Text
                variant="headline"
                color={budget.state === 'ok' ? 'primary' : budget.state === 'warn' ? 'warning' : 'critical'}
              >
                {`${budget.percent}%`}
              </Text>
            }
            onPress={() => onPick(budget.categoryId)}
          />
        ))}
      </List>
    </Section>
  );
}

function FilterBar({
  filters,
  categories,
  sources,
  go,
}: {
  filters: Filters;
  categories: Category[];
  sources: Source[];
  go: (changes: Query) => void;
}) {
  const [q, setQ] = useState(filters.q ?? '');
  const [from, setFrom] = useState<CalendarDate | null>(filters.from ? parseDate(filters.from) : null);
  const [to, setTo] = useState<CalendarDate | null>(filters.to ? parseDate(filters.to) : null);
  const any = [{ id: '', label: 'All' }];
  return (
    <Stack gap="md">
      <SegmentedControl
        label="Period"
        items={periods}
        selectedKey={filters.period}
        onSelectionChange={(key) => go({ period: key === 'month' ? undefined : key, from: undefined, to: undefined })}
      />
      {filters.period === 'custom' ? (
        <Row gap="sm" wrap align="end">
          <DateTimeField label="From" granularity="day" value={from} onChange={setFrom} />
          <DateTimeField label="To" granularity="day" value={to} onChange={setTo} />
          <Button
            variant="tinted"
            isDisabled={!from || !to}
            onPress={() => go({ period: 'custom', from: from?.toString(), to: to?.toString() })}
          >
            Show
          </Button>
        </Row>
      ) : null}
      <SearchField
        variant="inline"
        aria-label="Search merchants and notes"
        placeholder="Search merchants and notes"
        value={q}
        onChange={setQ}
        onSubmit={() => go({ q: q.trim() || undefined })}
        onClear={() => go({ q: undefined })}
      />
      <Row gap="sm" wrap align="end">
        <Select
          label="Category"
          items={[...any, ...categories.map((category) => ({ id: String(category.id), label: category.name }))]}
          selectedKey={filters.category.length === 1 ? String(filters.category[0]) : ''}
          onSelectionChange={(key) => go({ category: key ? String(key) : undefined })}
        />
        <Select
          label="Paid with"
          items={[...any, ...sources.map((source) => ({ id: String(source.id), label: source.label }))]}
          selectedKey={filters.source.length === 1 ? String(filters.source[0]) : ''}
          onSelectionChange={(key) => go({ source: key ? String(key) : undefined })}
        />
        <Switch isSelected={filters.discarded} onChange={(value) => go({ discarded: value || undefined })}>
          Show discarded
        </Switch>
        {filters.count ? (
          <Button
            variant="plain"
            onPress={() => {
              setQ('');
              router.get('/money', filters.period === 'month' ? {} : { period: filters.period }, keep);
            }}
          >
            {`Clear filters (${filters.count})`}
          </Button>
        ) : null}
      </Row>
      {filters.tag.length ? (
        <Row gap="xs" wrap>
          {filters.tag.map((tag) => (
            <Badge key={tag}>{`#${tag}`}</Badge>
          ))}
        </Row>
      ) : null}
    </Stack>
  );
}

function BreakdownSection({ breakdown, onPick }: { breakdown: Breakdown; onPick: (id: number | null) => void }) {
  if (breakdown.count === 0) return null;
  const top = breakdown.categories[0]?.total ?? 0;
  return (
    <Section title="Where it went">
      <Stack gap="md">
        <Text variant="headline">{`${formatMoney(breakdown.total)} across ${breakdown.count} expense${breakdown.count === 1 ? '' : 's'}`}</Text>
        <List>
          {breakdown.categories.map((row) => (
            <ListRow
              key={row.id ?? 'none'}
              title={row.name}
              subtitle={
                <Meter
                  label={`${row.name} share`}
                  max={top}
                  segments={[{ label: row.name, value: row.total, hue: 'mint' }]}
                />
              }
              trailing={<Text>{formatMoney(row.total)}</Text>}
              onPress={row.id !== null ? () => onPick(row.id) : undefined}
            />
          ))}
        </List>
        {breakdown.merchants.length ? (
          <>
            <Text variant="subheadline" color="secondary">
              Top merchants
            </Text>
            <List>
              {breakdown.merchants.map((row) => (
                <ListRow
                  key={row.merchant}
                  title={row.merchant}
                  subtitle={`${row.count} expense${row.count === 1 ? '' : 's'}`}
                  trailing={<Text>{formatMoney(row.total)}</Text>}
                />
              ))}
            </List>
          </>
        ) : null}
      </Stack>
    </Section>
  );
}

function Ledger({
  expenses,
  pagination,
  filters,
  go,
  onEdit,
}: {
  expenses: Expense[];
  pagination: Props['pagination'];
  filters: Filters;
  go: (changes: Query) => void;
  onEdit: (expense: Expense) => void;
}) {
  const pages = Math.max(1, Math.ceil(pagination.total / pagination.perPage));
  if (!expenses.length) {
    return (
      <Banner tone="info" title="No expenses in this range">
        {filters.count ? 'Try fewer filters or another period.' : 'Add one with Add expense.'}
      </Banner>
    );
  }
  return (
    <Stack gap="md">
      <List>
        {expenses.map((expense) => (
          <ListRow
            key={expense.id}
            leading={<Symbol icon="money" hue={expense.status === 'discarded' ? 'gray' : 'mint'} />}
            title={`${expense.merchant ?? 'Unknown merchant'} · ${amountLine(expense)}`}
            subtitle={[
              formatDate(expense.spentOn) + (expense.spentTime ? ` ${expense.spentTime}` : ''),
              expense.category?.name ?? 'No category',
              expense.source?.label,
              expense.tags.map((tag) => `#${tag}`).join(' ') || null,
              expense.status === 'discarded' ? (reasonLabel[expense.discardReason ?? ''] ?? 'Discarded') : null,
            ]
              .filter(Boolean)
              .join(' · ')}
            trailing={
              expense.status === 'discarded' ? (
                <Button size="sm" variant="plain" onPress={() => router.post(`/money/${expense.id}/restore`, {}, keep)}>
                  Restore
                </Button>
              ) : expense.noteId ? (
                <Link href={`/notes/${expense.noteId}`}>Receipt</Link>
              ) : undefined
            }
            onPress={expense.status === 'discarded' || expense.noteId ? undefined : () => onEdit(expense)}
          />
        ))}
      </List>
      {pages > 1 ? (
        <Row gap="sm" align="center">
          <Button variant="plain" isDisabled={pagination.page <= 1} onPress={() => go({ page: pagination.page - 1 })}>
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
  );
}

function ExpenseForm({ expense, onDone }: { expense: Expense | null; onDone: () => void }) {
  const { today, categories, sources, kinds, errors = {} } = usePage<Props>().props;
  const [amount, setAmount] = useState(expense ? majorText(expense.amount, expense.currency) : '');
  const [currency, setCurrency] = useState(expense?.currency ?? 'BDT');
  const [amountBdt, setAmountBdt] = useState(
    expense && expense.currency !== 'BDT' ? majorText(expense.amountBdt, 'BDT') : '',
  );
  const [spentOn, setSpentOn] = useState<CalendarDate | null>(parseDate(expense?.spentOn ?? today));
  const [spentTime, setSpentTime] = useState(expense?.spentTime ?? '');
  const [merchant, setMerchant] = useState(expense?.merchant ?? '');
  const [kind, setKind] = useState(expense?.kind ?? 'purchase');
  const [category, setCategory] = useState<string>(expense?.category ? String(expense.category.id) : '');
  const [source, setSource] = useState<string>(expense?.source ? String(expense.source.id) : '');
  const [tags, setTags] = useState(expense?.tags.join(', ') ?? '');
  const [note, setNote] = useState(expense?.note ?? '');
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState(false);
  const categoryChanged = category !== (expense?.category ? String(expense.category.id) : '');
  const foreign = currency.trim().toUpperCase() !== 'BDT';

  const submit = (log: boolean) => {
    setBusy(true);
    const data = {
      amount,
      currency: currency.trim().toUpperCase() || 'BDT',
      amount_bdt: foreign ? amountBdt : null,
      spent_on: spentOn?.toString() ?? null,
      spent_time: spentTime.trim() ? spentTime.trim() : null,
      merchant,
      kind,
      category_id: category ? Number(category) : null,
      payment_source_id: source ? Number(source) : null,
      tags: tags
        .split(/[,\s]+/)
        .map((tag) => tag.trim())
        .filter(Boolean),
      note,
      remember: categoryChanged && merchant.trim() !== '' && remember,
      log,
    };
    const options = { ...keep, onSuccess: onDone, onFinish: () => setBusy(false) };
    if (expense) router.put(`/money/${expense.id}`, data, options);
    else router.post('/money', data, options);
  };

  return (
    <Form
      aria-label={expense ? 'Edit expense' : 'Add an expense'}
      validationErrors={errors}
      onSubmit={(event) => {
        event.preventDefault();
        submit(false);
      }}
    >
      <Stack gap="lg">
        {expense?.sourceText ? (
          <Banner tone="info" title="From the message">
            {expense.sourceText}
          </Banner>
        ) : null}
        <FormRow>
          <TextField label="Amount" name="amount" value={amount} onChange={setAmount} isRequired inputMode="decimal" />
          <TextField label="Currency" name="currency" value={currency} onChange={setCurrency} maxLength={3} />
        </FormRow>
        {foreign ? (
          <FormRow>
            <TextField
              label="Amount in BDT"
              name="amount_bdt"
              value={amountBdt}
              onChange={setAmountBdt}
              inputMode="decimal"
              description="Leave it empty to use today's rate."
            />
          </FormRow>
        ) : null}
        <FormRow>
          <DateTimeField
            label="Day"
            name="spent_on"
            granularity="day"
            value={spentOn}
            onChange={setSpentOn}
            isRequired
          />
          <TextField
            label="Time"
            name="spent_time"
            value={spentTime}
            onChange={setSpentTime}
            placeholder="14:30"
            maxLength={5}
          />
        </FormRow>
        <FormRow>
          <TextField label="Merchant" name="merchant" value={merchant} onChange={setMerchant} maxLength={200} />
        </FormRow>
        <FormRow>
          <Select
            label="Category"
            name="category_id"
            placeholder="No category"
            items={categories.map((c) => ({ id: String(c.id), label: c.name }))}
            selectedKey={category || null}
            onSelectionChange={(key) => setCategory(key ? String(key) : '')}
          />
          <Select
            label="Paid with"
            name="payment_source_id"
            placeholder="Cash"
            items={sources.map((s) => ({ id: String(s.id), label: s.label }))}
            selectedKey={source || null}
            onSelectionChange={(key) => setSource(key ? String(key) : '')}
          />
        </FormRow>
        {categoryChanged && merchant.trim() !== '' ? (
          <Switch isSelected={remember} onChange={setRemember}>
            {`Use this category for ${merchant.trim()} from now on`}
          </Switch>
        ) : null}
        <FormRow>
          <Select
            label="Kind"
            name="kind"
            items={kinds.map((k) => ({ id: k.value, label: k.label }))}
            selectedKey={kind}
            onSelectionChange={(key) => key && setKind(String(key))}
          />
          <TextField label="Tags" name="tags" value={tags} onChange={setTags} description="Separate with commas." />
        </FormRow>
        <FormRow>
          <TextArea label="Note" name="note" value={note} onChange={setNote} maxLength={2000} />
        </FormRow>
        <Row gap="sm" wrap>
          {expense?.status === 'pending' ? (
            <Button variant="primary" onPress={() => submit(true)} isDisabled={busy || amount.trim() === ''}>
              Save and log
            </Button>
          ) : null}
          <Button
            type="submit"
            variant={expense?.status === 'pending' ? 'secondary' : 'primary'}
            isDisabled={busy || amount.trim() === '' || spentOn === null}
          >
            {expense ? 'Save' : 'Log expense'}
          </Button>
          <Button variant="secondary" onPress={onDone}>
            Cancel
          </Button>
          {expense && expense.status !== 'discarded' ? (
            <Button
              variant="plain"
              tone="critical"
              isDisabled={busy}
              onPress={() =>
                router.post(`/money/${expense.id}/discard`, { reason: 'not_expense' }, { ...keep, onSuccess: onDone })
              }
            >
              Discard
            </Button>
          ) : null}
        </Row>
      </Stack>
    </Form>
  );
}
