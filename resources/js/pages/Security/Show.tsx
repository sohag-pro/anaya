import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  Link,
  List,
  ListRow,
  Menu,
  MenuItem,
  MenuTrigger,
  Page,
  PageHeader,
  Prose,
  Row,
  Section,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  TextArea,
} from '@anaya/ui';
import {
  boardState,
  coverageHint,
  coverageLabel,
  coverageOf,
  coverageTone,
  cvssText,
  epssText,
  filterQuery,
  hasFilters,
  packageLine,
  scopeLabel,
  severityHue,
  severityLabel,
  severityTone,
  statusLabel,
  type Alert,
  type Counts,
  type Filters,
  type RepoSummary,
} from '@/domain/security';
import { formatDate, formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { SecurityFilterBar, SecurityStrip } from '@/patterns/SecurityFilters';

interface Props {
  repository: RepoSummary;
  filters: Filters;
  strip: Counts;
  alerts: Alert[];
  total: number;
  page: number;
  pages: number;
  opened: Alert | null;
  githubError: string | null;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

export default function SecurityShow() {
  useLive(['security']);
  const props = usePage<Props>().props;
  const { repository: repo, filters, strip, alerts, total, page, pages, status, error, githubError } = props;
  const [openId, setOpenId] = useState<number | null>(props.opened?.id ?? null);
  const opened = alerts.find((alert) => alert.id === openId) ?? (props.opened?.id === openId ? props.opened : null);
  const coverage = coverageOf(repo.coverage);
  const headline = boardState(strip);
  const visit = (change: Partial<Filters>, nextPage?: number) => {
    const query = Object.fromEntries(
      Object.entries({ ...filterQuery(filters, change), page: nextPage && nextPage > 1 ? nextPage : undefined }).filter(
        ([, value]) => value !== undefined,
      ),
    );
    router.get(`/security/${repo.id}`, query, { ...keep, replace: true });
  };
  const post = (path: string) => router.post(path, {}, keep);

  return (
    <Page>
      <Head title={`${repo.fullName} security`} />
      <PageHeader
        title={repo.fullName}
        subtitle={[
          coverageLabel[coverage],
          repo.scannedAt ? `Scanned ${formatRelative(repo.scannedAt)}` : 'Never scanned',
        ].join(' · ')}
        actions={
          <Row gap="sm" align="center">
            <StatusLabel tone={headline.tone} label={headline.label} />
            <Button variant="tinted" icon="refresh" onPress={() => post(`/security/${repo.id}/scan`)}>
              Scan now
            </Button>
            <MenuTrigger>
              <Button variant="plain" icon="ellipsis" label={`More for ${repo.fullName}`} />
              <Menu>
                <MenuItem
                  id="acknowledge"
                  label="Acknowledge every open alert"
                  icon="check"
                  onAction={() => post(`/security/${repo.id}/acknowledge`)}
                />
                <MenuItem
                  id="github"
                  label="Open on GitHub"
                  icon="arrow-up-right"
                  onAction={() => window.open(`${repo.url}/security/dependabot`, '_blank', 'noopener')}
                />
                <MenuItem id="board" label="Back to the board" icon="security" onAction={() => router.visit('/security')} />
              </Menu>
            </MenuTrigger>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {repo.error ? (
          <Banner tone="warning" title="The last scan failed">
            {repo.errorCount > 1 ? `${repo.error} (${repo.errorCount} times in a row)` : repo.error}
          </Banner>
        ) : null}
        {coverage !== 'github' ? (
          <Banner tone={coverageTone[coverage] === 'critical' ? 'critical' : 'warning'} title={coverageLabel[coverage]}>
            {coverageHint[coverage]}
          </Banner>
        ) : null}
        {githubError ? <Banner tone="warning">{githubError}</Banner> : null}
        <SecurityStrip counts={strip} />
        <Section title={statusLabel[filters.state]} count={total}>
          <Stack gap="lg">
            <SecurityFilterBar filters={filters} onChange={(change) => visit(change)} />
            {alerts.length ? (
              <List>
                {alerts.map((alert) => (
                  <ListRow
                    key={alert.id}
                    leading={<Symbol icon="security" hue={alert.kev ? 'red' : severityHue[alert.severity]} />}
                    title={`${alert.canonicalId} · ${alert.package}`}
                    subtitle={
                      <Stack gap="xs">
                        {alert.summary ? <Text variant="footnote">{alert.summary}</Text> : null}
                        <Text variant="footnote" color="secondary">
                          {[packageLine(alert), scopeLabel[alert.scope], alert.manifestPath].filter(Boolean).join(' · ')}
                        </Text>
                      </Stack>
                    }
                    trailing={
                      <Row gap="sm" align="center">
                        {alert.kev ? <StatusLabel tone="critical" label="Exploited" /> : null}
                        <StatusLabel tone={severityTone[alert.severity]} label={severityLabel[alert.severity]} />
                      </Row>
                    }
                    onPress={() => setOpenId(alert.id)}
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">
                {hasFilters(filters)
                  ? 'No alerts match these filters. Reset them to widen the view.'
                  : 'No open vulnerabilities in this repository.'}
              </Text>
            )}
            {pages > 1 ? (
              <Row gap="sm" align="center">
                <Button variant="plain" isDisabled={page <= 1} onPress={() => visit({}, page - 1)}>
                  Previous
                </Button>
                <Text variant="footnote" color="secondary">{`Page ${page} of ${pages}`}</Text>
                <Button variant="plain" isDisabled={page >= pages} onPress={() => visit({}, page + 1)}>
                  Next
                </Button>
              </Row>
            ) : null}
          </Stack>
        </Section>
      </Stack>
      <AlertSheet key={opened?.id ?? 'none'} alert={opened} onClose={() => setOpenId(null)} />
    </Page>
  );
}

function Fact({ label, value }: { label: string; value: string | null }) {
  if (!value) return null;
  return <ListRow title={label} trailing={<Text color="secondary">{value}</Text>} />;
}

function AlertSheet({ alert, onClose }: { alert: Alert | null; onClose(): void }) {
  const [dismissing, setDismissing] = useState(false);
  const form = useForm<{ reason: string }>({ reason: '' });
  if (!alert) return null;
  const live = alert.status === 'open' || alert.status === 'acknowledged';
  const act = (action: string) => router.post(`/security/alerts/${alert.id}/${action}`, {}, keep);
  const dismiss = (event: FormEvent) => {
    event.preventDefault();
    form.post(`/security/alerts/${alert.id}/dismiss`, { preserveScroll: true, onSuccess: onClose });
  };
  return (
    <Sheet size="md" isOpen onOpenChange={(open) => !open && onClose()} title={`${alert.canonicalId} · ${alert.package}`}>
      <Stack gap="lg">
        <Row gap="sm" wrap align="center">
          {alert.kev ? <StatusLabel tone="critical" label="Actively exploited" /> : null}
          <StatusLabel tone={severityTone[alert.severity]} label={severityLabel[alert.severity]} />
          <StatusLabel label={statusLabel[alert.status]} />
        </Row>
        {alert.summary ? <Text>{alert.summary}</Text> : null}
        {alert.dismissReason ? (
          <Text variant="footnote" color="secondary">{`Dismissed: ${alert.dismissReason}`}</Text>
        ) : null}
        <List>
          <Fact label="Package" value={alert.ecosystem ? `${alert.package} (${alert.ecosystem})` : alert.package} />
          <Fact label="Affected versions" value={alert.vulnerableRange} />
          <Fact label="Fixed in" value={alert.fixedVersion ?? 'No fix released yet'} />
          <Fact label="Manifest" value={alert.manifestPath} />
          <Fact label="Scope" value={scopeLabel[alert.scope]} />
          <Fact label="CVSS" value={cvssText(alert.cvss)} />
          <Fact label="Exploit chance" value={epssText(alert.epss, alert.epssPercentile)} />
          <Fact label="On the CISA list since" value={alert.kevAddedAt ? formatDate(alert.kevAddedAt) : null} />
          <Fact label="Published" value={alert.publishedAt ? formatDate(alert.publishedAt) : null} />
          <Fact label="First seen" value={alert.firstSeenAt ? formatRelative(alert.firstSeenAt) : null} />
        </List>
        {alert.description ? (
          <Section title="Advisory">
            <Prose>{alert.description}</Prose>
          </Section>
        ) : null}
        {alert.links.length ? (
          <Section title="Links">
            <Stack gap="sm">
              {alert.links.map((link) => (
                <Link key={link.href} href={link.href} target="_blank" rel="noopener noreferrer">
                  {link.label === 'Reference' ? link.href : link.label}
                </Link>
              ))}
            </Stack>
          </Section>
        ) : null}
        {dismissing ? (
          <Form onSubmit={dismiss} validationErrors={form.errors} aria-label="Dismiss the alert">
            <Stack gap="md">
              <TextArea
                label="Why dismiss it"
                name="reason"
                isRequired
                autoFocus
                placeholder="Only used by development tooling"
                description="Dismissed alerts leave the badge, pushes and digests. Scans keep them dismissed."
                value={form.data.reason}
                errorMessage={form.errors.reason}
                onChange={(value) => {
                  form.setData('reason', value);
                  form.clearErrors('reason');
                }}
              />
              <FormRow variant="actions">
                <Button variant="plain" onPress={() => setDismissing(false)}>
                  Cancel
                </Button>
                <Button variant="primary" tone="critical" type="submit" isPending={form.processing}>
                  Dismiss
                </Button>
              </FormRow>
            </Stack>
          </Form>
        ) : (
          <Row gap="sm" wrap>
            {alert.status === 'open' ? (
              <Button variant="tinted" icon="check" onPress={() => act('acknowledge')}>
                Acknowledge
              </Button>
            ) : null}
            {live ? (
              <Button variant="plain" onPress={() => setDismissing(true)}>
                Dismiss
              </Button>
            ) : null}
            {alert.status === 'dismissed' ? (
              <Button variant="plain" onPress={() => act('restore')}>
                Put back on the board
              </Button>
            ) : null}
          </Row>
        )}
      </Stack>
    </Sheet>
  );
}
