import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Checkbox,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  Section,
  Select,
  Stack,
  StatusLabel,
  Switch,
  Symbol,
  Text,
} from '@anaya/ui';
import {
  coverageLabel,
  coverageOf,
  coverageTone,
  parseSeverities,
  severities,
  severitiesText,
  severityLabel,
  toggleSeverity,
  type RepoSummary,
} from '@/domain/security';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Values {
  enabled: boolean;
  alerts: boolean;
  scan_minutes: string;
  epss_threshold: string;
  severities: string;
}

interface Props {
  values: Values;
  timezone: string;
  repositories: (RepoSummary & { open: number })[];
  githubError: string | null;
  status: string | null;
  error: string | null;
  errors: Partial<Record<keyof Values, string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

const cadenceItems = ['5', '15', '30', '60'].map((id) => ({ id, label: id === '60' ? 'Every hour' : `Every ${id} minutes` }));
const epssItems = ['0.05', '0.10', '0.20', '0.50'].map((id) => ({ id, label: `${Math.round(Number(id) * 100)}% or more` }));

export default function VulnerabilitiesSettings() {
  useLive(['security']);
  const { values, timezone, repositories, githubError, status, error, errors } = usePage<Props>().props;
  const save = (data: Partial<Values>) => router.put('/settings/vulnerabilities', data, keep);
  const paging = parseSeverities(values.severities);
  const zone = timezone.replaceAll('_', ' ');

  return (
    <Page width="readable">
      <Head title="Security alert settings" />
      <PageHeader title="Security alerts" subtitle="How often Dependabot alerts are read and which ones reach you." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {githubError ? <Banner tone="warning">{githubError}</Banner> : null}
        <Form aria-label="Scans" validationErrors={errors}>
          <FormSection
            title="Scans"
            footer="Each scan reads the repositories scanned longest ago first and stops when GitHub's rate limit runs low. Every repository is also scanned nightly."
          >
            <FormRow>
              <Switch isSelected={values.enabled} onChange={(enabled) => save({ enabled })}>
                Scan repositories for vulnerable dependencies
              </Switch>
            </FormRow>
            <FormRow>
              <Select
                label="Scan"
                name="scan_minutes"
                items={cadenceItems}
                selectedKey={values.scan_minutes}
                errorMessage={errors.scan_minutes}
                onSelectionChange={(key) => key && save({ scan_minutes: String(key) })}
              />
            </FormRow>
            <FormRow variant="actions">
              <Button
                variant="tinted"
                icon="refresh"
                isDisabled={!values.enabled}
                onPress={() => router.post('/settings/vulnerabilities/scan', {}, keep)}
              >
                Scan every repository now
              </Button>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Alerts" validationErrors={errors}>
          <FormSection
            title="Alerts"
            footer={`Actively exploited and critical alerts push at once. The rest wait for the digest at 09:00 and 17:00 in ${zone}. Actively exploited CVEs always alert, and development-only dependencies never do.`}
          >
            <FormRow>
              <Switch isSelected={values.alerts} onChange={(alerts) => save({ alerts })}>
                Send security pushes and digests
              </Switch>
            </FormRow>
            <FormRow>
              <Stack gap="sm">
                <Text variant="footnote" color="secondary">
                  Alert on these severities
                </Text>
                <Row gap="md" wrap>
                  {severities.map((severity) => (
                    <Checkbox
                      key={severity}
                      isSelected={paging.includes(severity)}
                      onChange={(on) => save({ severities: severitiesText(toggleSeverity(paging, severity, on)) })}
                    >
                      {severityLabel[severity]}
                    </Checkbox>
                  ))}
                </Row>
                {paging.length === 0 ? (
                  <Text variant="footnote" color="secondary">
                    No severity chosen: only exploited CVEs and likely exploits alert.
                  </Text>
                ) : null}
              </Stack>
            </FormRow>
            <FormRow>
              <Select
                label="Also alert when the chance of exploitation is"
                name="epss_threshold"
                description="The EPSS score: how likely an exploit is in the next 30 days, whatever the severity."
                items={epssItems}
                selectedKey={values.epss_threshold}
                errorMessage={errors.epss_threshold}
                onSelectionChange={(key) => key && save({ epss_threshold: String(key) })}
              />
            </FormRow>
          </FormSection>
        </Form>
        <Section title="Coverage" count={repositories.length}>
          {repositories.length ? (
            <List>
              {repositories.map((repo) => {
                const coverage = coverageOf(repo.coverage);
                return (
                  <ListRow
                    key={repo.id}
                    leading={<Symbol icon="branch" hue={coverage === 'github' ? 'indigo' : 'gray'} />}
                    title={repo.fullName}
                    subtitle={
                      <Stack gap="xs">
                        <Text variant="footnote" color="secondary">
                          {[
                            repo.scannedAt ? `Scanned ${formatRelative(repo.scannedAt)}` : 'Never scanned',
                            repo.open === 1 ? '1 open alert' : `${repo.open} open alerts`,
                          ].join(' · ')}
                        </Text>
                        {repo.error ? (
                          <Text variant="footnote">
                            {repo.errorCount > 1 ? `${repo.errorCount} failures: ${repo.error}` : repo.error}
                          </Text>
                        ) : null}
                      </Stack>
                    }
                    trailing={
                      <Row gap="sm" align="center">
                        <StatusLabel tone={coverageTone[coverage]} label={coverageLabel[coverage]} />
                        <Button
                          variant="plain"
                          icon="refresh"
                          label={`Scan ${repo.fullName}`}
                          isDisabled={!values.enabled}
                          onPress={() => router.post(`/security/${repo.id}/scan`, {}, keep)}
                        />
                      </Row>
                    }
                    onPress={() => router.visit(`/security/${repo.id}`)}
                  />
                );
              })}
            </List>
          ) : (
            <Text color="secondary">No repositories watched. Add them under Repositories first.</Text>
          )}
        </Section>
      </Stack>
    </Page>
  );
}
