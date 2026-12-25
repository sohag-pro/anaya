import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  Link,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  NumberField,
  Page,
  PageHeader,
  Row,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Symbol,
  Text,
  useShell,
  TextField,
} from '@anaya/ui';
import {
  accountState,
  deliveryLabel,
  filterLabel,
  senderLine,
  sourceLine,
  subjectOf,
  verdictLabel,
  verdictTone,
  type Account,
  type Mail,
  type MailDetail,
  type MailFilter,
  type Rule,
} from '@/domain/mail';
import { formatDateTime, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

type Tab = 'feed' | 'accounts' | 'rules';

interface Props {
  tab: Tab;
  filter: MailFilter;
  counts: Record<MailFilter, number>;
  mails: Mail[];
  pagination: { page: number; perPage: number; total: number };
  open: MailDetail | null;
  accounts: Account[];
  rules: Rule[];
  alerts: boolean;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

const tabs = [
  { id: 'feed', label: 'Mail' },
  { id: 'accounts', label: 'Inboxes' },
  { id: 'rules', label: 'Rules' },
];

const filters: MailFilter[] = ['all', 'pending', 'now', 'digest', 'ignore'];

type Query = Record<string, string | number | undefined>;

function visit(query: Query) {
  const clean = Object.fromEntries(Object.entries(query).filter(([, value]) => value !== undefined && value !== ''));
  router.get('/mail', clean, { ...keep, replace: true });
}

export default function MailIndex() {
  useLive(['mail']);
  const props = usePage<Props>().props;
  const { tab, filter, status, error, alerts } = props;
  usePoll(30_000, { only: ['mails', 'counts', 'accounts'] });
  const base: Query = {
    tab: tab === 'feed' ? undefined : tab,
    v: filter === 'all' ? undefined : filter,
  };

  return (
    <Page>
      <Head title="Mail" />
      <PageHeader
        title="Mail"
        subtitle="Important mail from your inboxes, summarised. Urgent mail alerts at once; the rest waits for a digest."
        actions={
          <Row gap="sm" align="center">
            <Switch isSelected={alerts} onChange={(value) => router.put('/settings/mail', { alerts: value }, keep)}>
              Alerts
            </Switch>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label="More for Mail" />
              <Menu>
                <MenuItem
                  id="settings"
                  label="Digest and quiet hours"
                  icon="settings"
                  onAction={() => router.visit('/settings/mail')}
                />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <SegmentedControl
          label="Show"
          items={tabs}
          selectedKey={tab}
          onSelectionChange={(key) => visit({ tab: key === 'feed' ? undefined : key })}
        />
        {tab === 'feed' ? <Feed props={props} base={base} /> : null}
        {tab === 'accounts' ? <Accounts accounts={props.accounts} /> : null}
        {tab === 'rules' ? <Rules rules={props.rules} /> : null}
      </Stack>
      <MailSheet mail={props.open} onClose={() => visit({ ...base, page: props.pagination.page > 1 ? props.pagination.page : undefined })} />
    </Page>
  );
}

function Feed({ props, base }: { props: Props; base: Query }) {
  const { mails, counts, filter, pagination } = props;
  const pages = Math.max(1, Math.ceil(pagination.total / pagination.perPage));
  const compact = useShell().densityComputed === 'compact';
  const choices = filters.map((id) => ({ id, label: `${filterLabel[id]} ${counts[id]}` }));
  const pick = (key: string | number | null) => key !== null && visit({ v: key === 'all' ? undefined : String(key) });
  return (
    <Section title={filterLabel[filter]} count={pagination.total}>
      <Stack gap="lg">
        {compact ? (
          <Select label="Show" items={choices} selectedKey={filter} onSelectionChange={pick} />
        ) : (
          <SegmentedControl label="Filter by verdict" items={choices} selectedKey={filter} onSelectionChange={pick} />
        )}
        {mails.length ? (
          <List>
            {mails.map((mail) => (
              <ListRow
                key={mail.id}
                leading={<Symbol icon="mail" hue={mail.verdict === 'now' ? 'red' : mail.verdict === 'ignore' ? 'gray' : 'blue'} />}
                title={subjectOf(mail)}
                subtitle={
                  <Stack gap="xs">
                    <Text variant="footnote" color="secondary">
                      {[senderLine(mail), formatRelative(mail.receivedAt), mail.account].filter(Boolean).join(' · ')}
                    </Text>
                    {mail.summary ? <Text variant="footnote">{mail.summary}</Text> : null}
                    {mail.rule && mail.verdict === 'ignore' ? (
                      <Text variant="footnote" color="secondary">
                        {mail.rule}
                      </Text>
                    ) : null}
                  </Stack>
                }
                trailing={
                  mail.verdict ? (
                    <StatusLabel tone={verdictTone[mail.verdict]} label={verdictLabel[mail.verdict]} />
                  ) : (
                    <StatusLabel label="Reading" live />
                  )
                }
                onPress={() => visit({ ...base, page: pagination.page > 1 ? pagination.page : undefined, open: mail.id })}
              />
            ))}
          </List>
        ) : (
          <Text color="secondary">
            {props.accounts.length ? 'No mail here yet.' : 'No inbox linked yet. Link one under Inboxes.'}
          </Text>
        )}
        {pages > 1 ? (
          <Row gap="sm" align="center">
            <Button
              variant="plain"
              isDisabled={pagination.page <= 1}
              onPress={() => visit({ ...base, page: pagination.page - 1 })}
            >
              Newer
            </Button>
            <Text variant="footnote" color="secondary">{`Page ${pagination.page} of ${pages}`}</Text>
            <Button
              variant="plain"
              isDisabled={pagination.page >= pages}
              onPress={() => visit({ ...base, page: pagination.page + 1 })}
            >
              Older
            </Button>
          </Row>
        ) : null}
      </Stack>
    </Section>
  );
}

const actionLabel: Record<string, string> = {
  task: 'Proposed a task',
  read: 'Marked read',
  archive: 'Archived',
  mute: 'Muted the sender',
};

function MailSheet({ mail, onClose }: { mail: MailDetail | null; onClose(): void }) {
  const [busy, setBusy] = useState<string | null>(null);
  const act = (action: string) => {
    if (!mail) return;
    setBusy(action);
    router.post(`/mail/${mail.id}/${action}`, {}, { ...keep, onFinish: () => setBusy(null) });
  };
  const source = mail ? sourceLine(mail) : null;
  return (
    <Sheet size="md" isOpen={mail !== null} onOpenChange={(open) => !open && onClose()} title={mail ? subjectOf(mail) : 'Mail'}>
      {mail ? (
        <Stack gap="lg">
          <Stack gap="xs">
            <Text>{mail.fromEmail && mail.fromName ? `${senderLine(mail)} <${mail.fromEmail}>` : senderLine(mail)}</Text>
            <Text variant="footnote" color="secondary">
              {[formatDateTime(mail.receivedAt), mail.account].filter(Boolean).join(' · ')}
            </Text>
            <Row gap="sm" wrap align="center">
              {mail.verdict ? <StatusLabel tone={verdictTone[mail.verdict]} label={verdictLabel[mail.verdict]} /> : null}
              <StatusLabel label={deliveryLabel[mail.delivery]} />
              {source ? (
                <Text variant="footnote" color="secondary">
                  {source}
                </Text>
              ) : null}
            </Row>
          </Stack>
          {mail.summary ? (
            <Section title="Summary">
              <Stack gap="xs">
                {mail.summary.split('\n').map((line, index) => (
                  <Text key={index}>{line}</Text>
                ))}
              </Stack>
            </Section>
          ) : null}
          {mail.expenseId ? <Link href={`/money?focus=${mail.expenseId}`}>Open the expense in Money</Link> : null}
          {mail.taskId ? <Link href="/tasks">Proposed in Tasks</Link> : null}
          <Row gap="sm" wrap>
            <Button variant="tinted" icon="tasks" isPending={busy === 'task'} isDisabled={mail.taskId !== null} onPress={() => act('task')}>
              Propose a task
            </Button>
            <Button variant="plain" icon="check" isPending={busy === 'read'} onPress={() => act('read')}>
              Mark read
            </Button>
            <Button variant="plain" icon="download" isPending={busy === 'archive'} onPress={() => act('archive')}>
              Archive
            </Button>
            <Button variant="plain" tone="critical" isPending={busy === 'mute'} onPress={() => act('mute')}>
              Mute sender
            </Button>
          </Row>
          {mail.body ? (
            <Section title="Message">
              <Stack gap="sm">
                {mail.body.split(/\n{2,}/).map((paragraph, index) => (
                  <Text key={index} variant="footnote">
                    {paragraph}
                  </Text>
                ))}
              </Stack>
            </Section>
          ) : null}
          {mail.actions.length ? (
            <Section title="Done here">
              <List>
                {mail.actions.map((entry, index) => (
                  <ListRow key={index} title={actionLabel[entry.action] ?? entry.action} subtitle={formatDateTime(entry.at)} />
                ))}
              </List>
            </Section>
          ) : null}
        </Stack>
      ) : null}
    </Sheet>
  );
}

function Accounts({ accounts }: { accounts: Account[] }) {
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Account | null>(null);
  return (
    <Section title="Linked inboxes" count={accounts.length}>
      <Stack gap="md">
        {accounts.length ? (
          <List>
            {accounts.map((account) => {
              const state = accountState(account);
              return (
                <ListRow
                  key={account.id}
                  leading={<Symbol icon="inbox" hue="blue" />}
                  title={account.email}
                  subtitle={
                    <Stack gap="xs">
                      <StatusLabel tone={state.tone} label={state.label} />
                      <Text variant="footnote" color="secondary">
                        {[
                          account.provider === 'gmail' ? 'Gmail' : `${account.host}:${account.port}`,
                          account.lastCheckedAt ? `Checked ${formatRelative(account.lastCheckedAt)}` : null,
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      </Text>
                    </Stack>
                  }
                  trailing={
                    <Row gap="xs" align="center">
                      <Switch
                        isSelected={account.enabled}
                        onChange={(enabled) => router.post(`/mail/accounts/${account.id}/enabled`, { enabled }, keep)}
                      >
                        Check
                      </Switch>
                      <MenuTrigger>
                        <Button variant="plain" icon="ellipsis" label={`Actions for ${account.email}`} />
                        <Menu>
                          <MenuItem id="remove" label="Remove" destructive onAction={() => setRemoving(account)} />
                        </Menu>
                      </MenuTrigger>
                    </Row>
                  }
                />
              );
            })}
          </List>
        ) : (
          <Text color="secondary">No inbox linked yet. Anaya reads new mail with an app password and never sends any.</Text>
        )}
        <Stack gap="xs">
          <Button variant={accounts.length ? 'tinted' : 'primary'} icon="plus" onPress={() => setAdding(true)}>
            Link an inbox
          </Button>
          <Text variant="footnote" color="secondary">
            Inboxes are checked every 30 seconds. The password is stored encrypted and never shown again.
          </Text>
        </Stack>
      </Stack>
      <AddAccountSheet key={adding ? 'open' : 'closed'} isOpen={adding} onClose={() => setAdding(false)} />
      <Sheet
        isOpen={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={removing ? `Remove ${removing.email}?` : 'Remove inbox'}
      >
        <Stack gap="lg">
          <Text>The mail Anaya read from it goes too. Nothing changes in the inbox itself.</Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setRemoving(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              tone="critical"
              onPress={() =>
                removing && router.delete(`/mail/accounts/${removing.id}`, { ...keep, onFinish: () => setRemoving(null) })
              }
            >
              Remove inbox
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Section>
  );
}

interface AccountData {
  provider: 'gmail' | 'imap';
  email: string;
  password: string;
  host: string;
  port: number;
  encryption: 'ssl' | 'starttls' | 'none';
  validate_cert: boolean;
}

const encryptions = [
  { id: 'ssl', label: 'SSL/TLS' },
  { id: 'starttls', label: 'STARTTLS' },
  { id: 'none', label: 'None' },
];

function AddAccountSheet({ isOpen, onClose }: { isOpen: boolean; onClose(): void }) {
  const form = useForm<AccountData>({
    provider: 'gmail',
    email: '',
    password: '',
    host: '',
    port: 993,
    encryption: 'ssl',
    validate_cert: true,
  });
  const errors = form.errors as Partial<Record<keyof AccountData | 'connection', string>>;
  const set = <K extends keyof AccountData>(key: K, value: AccountData[K]) => {
    form.setData((data) => ({ ...data, [key]: value }));
    form.clearErrors(key, 'connection' as keyof AccountData);
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/mail/accounts', { ...keep, onSuccess: onClose });
  };
  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title="Link an inbox">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Link an inbox">
        <Stack gap="lg">
          {errors.connection ? <Banner tone="critical">{errors.connection}</Banner> : null}
          <SegmentedControl
            label="Provider"
            items={[
              { id: 'gmail', label: 'Gmail' },
              { id: 'imap', label: 'Other IMAP' },
            ]}
            selectedKey={form.data.provider}
            onSelectionChange={(key) => set('provider', key as AccountData['provider'])}
          />
          <FormSection>
            <FormRow>
              <TextField
                label="Address"
                name="email"
                type="email"
                isRequired
                autoFocus
                placeholder="you@example.com"
                value={form.data.email}
                errorMessage={errors.email}
                onChange={(value) => set('email', value)}
              />
            </FormRow>
            <FormRow>
              <TextField
                label="App password"
                name="password"
                type="password"
                isRequired
                description={
                  form.data.provider === 'gmail'
                    ? 'Create one in your Google account under Security, App passwords. Two-step verification must be on.'
                    : 'The mailbox password, or an app password if the host offers one.'
                }
                value={form.data.password}
                errorMessage={errors.password}
                onChange={(value) => set('password', value)}
              />
            </FormRow>
            {form.data.provider === 'imap' ? (
              <>
                <FormRow>
                  <TextField
                    label="IMAP host"
                    name="host"
                    isRequired
                    placeholder="mail.example.com"
                    value={form.data.host}
                    errorMessage={errors.host}
                    onChange={(value) => set('host', value)}
                  />
                </FormRow>
                <FormRow>
                  <NumberField
                    label="Port"
                    name="port"
                    minValue={1}
                    maxValue={65535}
                    formatOptions={{ useGrouping: false }}
                    value={form.data.port}
                    errorMessage={errors.port}
                    onChange={(value) => set('port', value)}
                  />
                </FormRow>
                <FormRow>
                  <Select
                    label="Security"
                    name="encryption"
                    items={encryptions}
                    selectedKey={form.data.encryption}
                    errorMessage={errors.encryption}
                    onSelectionChange={(key) => {
                      if (!key) return;
                      set('encryption', key as AccountData['encryption']);
                      set('port', key === 'ssl' ? 993 : 143);
                    }}
                  />
                </FormRow>
                <FormRow>
                  <Switch isSelected={form.data.validate_cert} onChange={(value) => set('validate_cert', value)}>
                    Check the server's certificate
                  </Switch>
                </FormRow>
              </>
            ) : null}
          </FormSection>
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              {form.processing ? 'Signing in…' : 'Sign in and link'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}

const kinds = [
  { id: 'mute', label: 'Mute' },
  { id: 'vip', label: 'VIP' },
];

function Rules({ rules }: { rules: Rule[] }) {
  const form = useForm<{ kind: 'mute' | 'vip'; pattern: string }>({ kind: 'mute', pattern: '' });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/mail/rules', { ...keep, onSuccess: () => form.reset('pattern') });
  };
  return (
    <Stack gap="section">
      <Section title="Sender rules" count={rules.length}>
        {rules.length ? (
          <List>
            {rules.map((rule) => (
              <ListRow
                key={rule.id}
                leading={<Symbol icon={rule.kind === 'mute' ? 'minus' : 'people'} hue={rule.kind === 'mute' ? 'gray' : 'pink'} />}
                title={rule.pattern}
                subtitle={rule.kind === 'mute' ? 'Muted: never surfaced' : 'VIP: never ignored'}
                trailing={
                  <Button
                    variant="plain"
                    icon="trash"
                    label={`Remove the rule for ${rule.pattern}`}
                    onPress={() => router.delete(`/mail/rules/${rule.id}`, keep)}
                  />
                }
              />
            ))}
          </List>
        ) : (
          <Text color="secondary">No rules yet. Mute a sender from a mail, or add one below.</Text>
        )}
      </Section>
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Add a rule">
        <FormSection
          title="Add a rule"
          footer="An address, or @domain for everyone there. People marked VIP count as VIP rules too."
        >
          <FormRow>
            <Select
              label="Kind"
              name="kind"
              items={kinds}
              selectedKey={form.data.kind}
              errorMessage={form.errors.kind}
              onSelectionChange={(key) => key && form.setData('kind', key as 'mute' | 'vip')}
            />
          </FormRow>
          <FormRow>
            <TextField
              label="Sender"
              name="pattern"
              isRequired
              placeholder="news@example.com or @example.com"
              value={form.data.pattern}
              errorMessage={form.errors.pattern}
              onChange={(value) => {
                form.setData('pattern', value);
                form.clearErrors('pattern');
              }}
            />
          </FormRow>
          <FormRow variant="actions">
            <Button variant="primary" type="submit" isPending={form.processing}>
              Add rule
            </Button>
          </FormRow>
        </FormSection>
      </Form>
    </Stack>
  );
}
