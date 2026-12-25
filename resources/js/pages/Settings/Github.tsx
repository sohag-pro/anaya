import { useState } from 'react';
import { Head, router, usePage, usePoll } from '@inertiajs/react';
import { Banner, Button, List, ListRow, Page, PageHeader, Section, Stack, StatusLabel, Text } from '@anaya/ui';
import { bucketLine, bucketTone, listOf, scopeRows, type Bucket, type GithubStatus } from '@/domain/repositories';
import { formatDateTime, formatRelative } from '@/lib/format';

interface Props {
  probe: GithubStatus | null;
  required: string[];
  cliPath: string;
  tokenSet: boolean;
  status: string | null;
  [key: string]: unknown;
}

const scopeLabel = {
  granted: { label: 'Granted', tone: 'success' },
  missing: { label: 'Missing', tone: 'critical' },
  unknown: { label: 'Not listed', tone: 'neutral' },
} as const;

const scopeUse: Record<string, string> = {
  repo: 'Read and write private repositories',
  workflow: 'Push changes to workflow files',
  security_events: 'Read code scanning and Dependabot alerts',
};

export default function GithubSettings() {
  const { probe, required, cliPath, tokenSet, status } = usePage<Props>().props;
  const [checking, setChecking] = useState(false);
  usePoll(5_000, { only: ['probe'] }, { autoStart: probe === null });
  const check = () => {
    setChecking(true);
    router.post('/settings/github/check', {}, { preserveScroll: true, onFinish: () => setChecking(false) });
  };

  return (
    <Page width="readable">
      <Head title="GitHub settings" />
      <PageHeader
        title="GitHub"
        subtitle="Anaya reaches GitHub through the gh CLI on this machine."
        actions={
          <Button variant="plain" icon="refresh" isPending={checking} onPress={check}>
            Check again
          </Button>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {probe === null ? (
          <Text color="secondary">Checking gh for the first time. This page updates by itself.</Text>
        ) : (
          <Details probe={probe} required={required} cliPath={cliPath} tokenSet={tokenSet} />
        )}
      </Stack>
    </Page>
  );
}

function Details({
  probe: status,
  required,
  cliPath,
  tokenSet,
}: Pick<Props, 'required' | 'cliPath' | 'tokenSet'> & { probe: GithubStatus }) {
  const rows = scopeRows(required, status);
  return (
    <>
      {status.error ? <Banner tone="critical" title="gh can't be used">{status.error}</Banner> : null}
      {status.missing_scopes.length ? (
        <Banner tone="warning" title="The token is missing scopes">
          {`Add ${listOf(status.missing_scopes)} with gh auth refresh --scopes ${status.missing_scopes.join(',')}, or make a new token with them.`}
        </Banner>
      ) : null}
      <Section title="Sign-in">
        <List>
          <ListRow
            title="Account"
            trailing={
              status.login ? <StatusLabel tone="success" label={status.login} /> : <StatusLabel tone="critical" label="Not signed in" />
            }
          />
          <ListRow
            title="Token"
            subtitle={tokenSet ? 'GITHUB_TOKEN in the environment' : 'The account gh auth login signed in to'}
          />
          <ListRow title="gh" subtitle={cliPath} trailing={<Text color="secondary">{status.version ?? 'Not found'}</Text>} />
          <ListRow
            title="Checked"
            trailing={<Text color="secondary">{formatRelative(status.checked_at)}</Text>}
          />
        </List>
      </Section>
      <Section title="Scopes">
        <Stack gap="sm">
          <List>
            {rows.map((row) => (
              <ListRow
                key={row.scope}
                title={row.scope}
                subtitle={scopeUse[row.scope]}
                trailing={<StatusLabel tone={scopeLabel[row.state].tone} label={scopeLabel[row.state].label} />}
              />
            ))}
          </List>
          {status.scopes === null && status.login ? (
            <Text variant="footnote" color="secondary">
              This token doesn't list its scopes, as fine-grained tokens don't. Give it repository contents, pull
              requests, issues, workflows and code scanning access.
            </Text>
          ) : null}
        </Stack>
      </Section>
      {status.rate ? (
        <Section title="Rate limit">
          <List>
            <BucketRow title="REST" bucket={status.rate.core} />
            {status.rate.graphql ? <BucketRow title="GraphQL" bucket={status.rate.graphql} /> : null}
            {status.rate.search ? <BucketRow title="Search" bucket={status.rate.search} /> : null}
          </List>
        </Section>
      ) : null}
    </>
  );
}

function BucketRow({ title, bucket }: { title: string; bucket: Bucket }) {
  return (
    <ListRow
      title={title}
      subtitle={`Fills again ${formatDateTime(bucket.reset)}`}
      trailing={<StatusLabel tone={bucketTone(bucket)} label={bucketLine(bucket)} />}
    />
  );
}
