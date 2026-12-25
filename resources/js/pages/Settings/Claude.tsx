import { Head, router, usePage, usePoll } from '@inertiajs/react';
import {
  Banner,
  Button,
  Card,
  CardHeader,
  Dot,
  Grid,
  List,
  ListRow,
  Meter,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Select,
  Stack,
  Switch,
  Symbol,
  Text,
  Tile,
  useShell,
} from '@anaya/ui';
import {
  billingDetail,
  billingLabel,
  forecastText,
  formatUsd,
  levelChoices,
  lockedText,
  probeReason,
  resetText,
  successText,
  windowTone,
  type BillingMode,
  type LimitWindow,
  type Levels,
  type ProbeReason,
} from '@/domain/claude';
import { formatDateTime, formatPercent, formatRelative } from '@/lib/format';

interface LoginState {
  id: 'agents' | 'limits';
  label: string;
  configured: boolean;
  down: boolean;
  since: string | null;
  detail: string | null;
  impact: string;
  command: string;
  steps: string[];
}

interface Billing {
  mode: BillingMode;
  since: string | null;
  reason: string | null;
  nextProbeAt: string | null;
  authFault: string | null;
  today: {
    apiSpendUsd: number;
    calls: { api: number; subscription: number };
    total: number;
    successRate: number | null;
  };
  monthApiSpendUsd: number;
}

interface Limits {
  configured: boolean;
  ok: boolean;
  reason: ProbeReason | null;
  error: string | null;
  stale: boolean;
  checkedAt: string | null;
  lastOkAt: string | null;
  subscription: string | null;
  windows: LimitWindow[];
  levels: Levels;
}

interface Hit {
  id: number;
  label: string;
  hitAt: string;
  resetsAt: string | null;
  recoveredAt: string | null;
  lockedMinutes: number;
}

interface Props {
  logins: LoginState[];
  billing: Billing;
  limits: Limits;
  hits: Hit[];
  hitStats: { week: number; month: number; open: number; lockedMinutes: number };
  settings: { alerts: boolean; session_level: number; weekly_level: number };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

function LoginCard({ login }: { login: LoginState }) {
  return (
    <Card>
      <CardHeader title={`${login.label} is signed out`} level={3} />
      <Text as="p" variant="subheadline" color="secondary">
        {[login.impact, login.since ? `Since ${formatRelative(login.since)}.` : null].filter(Boolean).join(' ')}
      </Text>
      {login.detail ? (
        <Text as="p" variant="footnote" color="secondary">
          {login.detail}
        </Text>
      ) : null}
      <Text as="p" variant="subheadline">
        Run this, then follow the steps:
      </Text>
      <Prose mono>{login.command}</Prose>
      <Prose>{login.steps.map((step, index) => `${index + 1}. ${step}`).join('\n')}</Prose>
      <Row controls wrap>
        <Button
          variant="tinted"
          onPress={() => router.post(`/settings/claude/logins/${login.id}/recheck`, {}, keep)}
        >
          Check again
        </Button>
      </Row>
    </Card>
  );
}

function WindowRow({ window, levels, compact }: { window: LimitWindow; levels: Levels; compact: boolean }) {
  const tone = windowTone(window, levels);
  const lines = [resetText(window.resetsAt), compact ? null : forecastText(window.forecast)].filter(Boolean);
  return (
    <Stack gap="xs">
      <Row gap="sm" justify="between">
        <Text variant="headline">{window.label}</Text>
        <Text color={tone === 'success' ? 'secondary' : tone}>{formatPercent(window.used, 1)}</Text>
      </Row>
      <Meter
        label={`${window.label} used`}
        max={100}
        segments={[{ label: 'Used', value: window.used, tone }]}
      />
      {lines.length ? (
        <Text variant="footnote" color="secondary">
          {lines.join(' · ')}
        </Text>
      ) : null}
    </Stack>
  );
}

export default function Claude() {
  const { logins, billing, limits, hits, hitStats, settings, status, error } = usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  usePoll(60_000, { only: ['logins', 'billing', 'limits', 'hits', 'hitStats'] });
  const down = logins.filter((login) => login.down);
  const levelItems = levelChoices.map((level) => ({ id: String(level), label: `${level}%` }));
  const save = (changes: Partial<Props['settings']>) => router.put('/settings/claude', changes, keep);

  return (
    <Page width="readable">
      <Head title="Claude · Settings" />
      <PageHeader title="Claude" subtitle="Sign-in, who pays for each call, and the plan's limits." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}

        {down.map((login) => (
          <LoginCard key={login.id} login={login} />
        ))}

        <Grid min="sm">
          <Tile
            symbol={<Symbol icon="money" hue="mint" />}
            label="API spend today"
            value={formatUsd(billing.today.apiSpendUsd)}
            detail={`${formatUsd(billing.monthApiSpendUsd)} this month`}
          />
          <Tile
            symbol={<Symbol icon="assistant" hue="purple" />}
            label="Calls today"
            value={String(billing.today.total)}
            detail={`${billing.today.calls.api} on the API, ${billing.today.calls.subscription} on the subscription`}
          />
          <Tile
            symbol={<Symbol icon="check-circle" hue="green" />}
            label="Succeeded"
            value={successText(billing.today.successRate)}
          />
        </Grid>

        <Section title="Billing">
          <Stack gap="md">
            {billing.authFault ? (
              <Banner tone="warning" title="The API key was rejected">
                Calls use the subscription for now. Fix ANTHROPIC_API_KEY on the server.
              </Banner>
            ) : null}
            <List>
              <ListRow
                leading={<Dot tone={billing.mode === 'fallback' ? 'warning' : 'success'} label={billingLabel[billing.mode]} />}
                title={billingLabel[billing.mode]}
                subtitle={[
                  billingDetail[billing.mode],
                  billing.since ? `Since ${formatRelative(billing.since)}.` : null,
                  billing.nextProbeAt ? `Next try of the API ${formatRelative(billing.nextProbeAt)}.` : null,
                ]
                  .filter(Boolean)
                  .join(' ')}
                trailing={
                  billing.mode === 'fallback' ? (
                    <Button size="sm" variant="tinted" onPress={() => router.post('/settings/claude/billing/probe', {}, keep)}>
                      Try the API now
                    </Button>
                  ) : undefined
                }
              />
              {logins.map((login) => (
                <ListRow
                  key={login.id}
                  leading={
                    <Dot
                      tone={login.down ? 'critical' : login.configured ? 'success' : 'neutral'}
                      label={login.down ? 'Signed out' : login.configured ? 'Signed in' : 'Not set up'}
                    />
                  }
                  title={login.label}
                  subtitle={login.down ? 'Signed out' : login.configured ? 'Working' : 'Not set up'}
                />
              ))}
            </List>
          </Stack>
        </Section>

        <Section title="Plan limits">
          <Stack gap="md">
            {limits.reason ? (
              <Banner tone={limits.reason === 'not_configured' ? 'info' : 'warning'}>
                {[
                  probeReason[limits.reason],
                  limits.error,
                  limits.stale && limits.lastOkAt ? `Showing the reading from ${formatDateTime(limits.lastOkAt)}.` : null,
                ]
                  .filter(Boolean)
                  .join(' ')}
              </Banner>
            ) : null}
            {limits.windows.length ? (
              <Stack gap="md">
                {limits.windows.map((window) => (
                  <WindowRow key={window.id} window={window} levels={limits.levels} compact={compact} />
                ))}
              </Stack>
            ) : (
              <Text color="secondary">No reading yet.</Text>
            )}
            <Row gap="sm" wrap align="center">
              <Button variant="tinted" onPress={() => router.post('/settings/claude/probe', {}, keep)}>
                Check now
              </Button>
              {limits.checkedAt ? (
                <Text variant="footnote" color="secondary">
                  Checked {formatRelative(limits.checkedAt)}
                </Text>
              ) : null}
            </Row>
          </Stack>
        </Section>

        <Section title="Limit hits" count={hitStats.month}>
          <Stack gap="md">
            <Text color="secondary">
              {`${hitStats.week} in the last 7 days. Locked for ${lockedText(hitStats.lockedMinutes, true)} over 30 days.`}
            </Text>
            {hits.length ? (
              <List>
                {hits.map((hit) => (
                  <ListRow
                    key={hit.id}
                    leading={
                      <Dot tone={hit.recoveredAt ? 'neutral' : 'critical'} label={hit.recoveredAt ? 'Recovered' : 'Locked'} />
                    }
                    title={hit.label}
                    subtitle={[
                      compact ? formatRelative(hit.hitAt) : formatDateTime(hit.hitAt),
                      lockedText(hit.lockedMinutes, hit.recoveredAt !== null),
                    ].join(' · ')}
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">No window has run out yet.</Text>
            )}
          </Stack>
        </Section>

        <Section title="Background work">
          <Stack gap="md">
            <Text color="secondary">Reviews and campaigns wait once a window reaches these levels, unless the API key carries the work.</Text>
            <Row gap="sm" wrap align="end">
              <Select
                label="Session"
                items={levelItems}
                selectedKey={String(settings.session_level)}
                onSelectionChange={(key) => save({ session_level: Number(key) })}
              />
              <Select
                label="Weekly"
                items={levelItems}
                selectedKey={String(settings.weekly_level)}
                onSelectionChange={(key) => save({ weekly_level: Number(key) })}
              />
            </Row>
            <Switch
              isSelected={settings.alerts}
              onChange={(value) => save({ alerts: value })}
              description="A notification when a login signs out, the API credit runs out or a limit is reached."
            >
              Tell me about Claude problems
            </Switch>
          </Stack>
        </Section>
      </Stack>
    </Page>
  );
}
