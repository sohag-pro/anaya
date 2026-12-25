import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  Icon,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  TextField,
} from '@anaya/ui';
import {
  campaignLine,
  countCampaigns,
  filterCampaigns,
  filterLabel,
  spendLine,
  statusHue,
  statusLabel,
  statusTone,
  type Campaign,
  type CampaignFilter,
  type CampaignRow,
} from '@/domain/campaigns';
import { useLive } from '@/lib/live';

interface RepoChoice {
  id: number;
  fullName: string;
  defaultBranch: string | null;
}

interface Props {
  campaigns: CampaignRow[];
  proposals: Campaign[];
  counts: { active: number; waiting: number; ready: number; completed: number };
  repositories: RepoChoice[];
  runner: boolean;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const filters: CampaignFilter[] = ['all', 'active', 'finished'];
const keep = { preserveScroll: true } as const;

export default function CampaignsIndex() {
  useLive(['campaigns']);
  const { campaigns, proposals, counts, repositories, runner, status, error } = usePage<Props>().props;
  const [filter, setFilter] = useState<CampaignFilter>('all');
  const [search, setSearch] = useState('');
  const [launching, setLaunching] = useState(false);
  const totals = countCampaigns(campaigns);
  const shown = filterCampaigns(campaigns, filter, search);
  const choices = filters.map((id) => ({ id, label: `${filterLabel[id]} ${totals[id]}` }));

  return (
    <Page>
      <Head title="Campaigns" />
      <PageHeader
        title="Campaigns"
        subtitle="One issue becomes one pull request, planned with you and built by a team of agents."
        actions={
          <Row gap="sm" align="center">
            <Button variant="plain" icon="inbox" onPress={() => router.visit('/inbox')}>
              {counts.waiting ? `Inbox ${counts.waiting}` : 'Inbox'}
            </Button>
            <Button variant="tinted" icon="plus" onPress={() => setLaunching(true)}>
              New campaign
            </Button>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {!runner ? (
          <Banner tone="info" title="Engineers need the runner">
            Planning works now. Building a plan needs the runner, which is off on this server.
          </Banner>
        ) : null}
        {proposals.length ? (
          <Section title="Proposed by the issue watch" count={proposals.length}>
            <List>
              {proposals.map((proposal) => (
                <ListRow
                  key={proposal.id}
                  leading={<Symbol icon="missions" hue="purple" />}
                  title={proposal.issueTitle}
                  subtitle={`${proposal.repo}#${proposal.issueNumber}`}
                  trailing={
                    <Row gap="sm" align="center">
                      <Button
                        variant="plain"
                        size="sm"
                        onPress={() => router.post(`/campaigns/${proposal.id}/dismiss`, {}, keep)}
                      >
                        Dismiss
                      </Button>
                      <Button
                        variant="tinted"
                        size="sm"
                        onPress={() => router.post(`/campaigns/${proposal.id}/engage`, {}, keep)}
                      >
                        Engage
                      </Button>
                    </Row>
                  }
                />
              ))}
            </List>
          </Section>
        ) : null}
        <Section title={filterLabel[filter]} count={shown.length}>
          <Stack gap="lg">
            <Select
              label="Show"
              items={choices}
              selectedKey={filter}
              onSelectionChange={(key) => key !== null && setFilter(key as CampaignFilter)}
            />
            <SearchField
              variant="inline"
              aria-label="Search campaigns"
              placeholder="Search campaigns"
              value={search}
              onChange={setSearch}
              onClear={() => setSearch('')}
            />
            {shown.length ? (
              <List>
                {shown.map((row) => (
                  <ListRow
                    key={row.id}
                    leading={<Symbol icon="missions" hue={statusHue(row.status)} />}
                    title={row.issueTitle}
                    subtitle={
                      <Stack gap="xs">
                        <Text variant="footnote" color="secondary">
                          {campaignLine(row)}
                        </Text>
                        <Text variant="footnote">{spendLine(row)}</Text>
                      </Stack>
                    }
                    trailing={
                      <Row gap="sm" align="center">
                        <StatusLabel tone={statusTone(row.status)} label={statusLabel[row.status]} />
                        <Icon name="chevron-right" />
                      </Row>
                    }
                    onPress={() => router.visit(`/campaigns/${row.id}`)}
                  />
                ))}
              </List>
            ) : (
              <Text color="secondary">
                {campaigns.length ? 'No campaign matches.' : 'No campaigns yet. Start one from an issue link.'}
              </Text>
            )}
          </Stack>
        </Section>
      </Stack>
      <LaunchSheet
        key={launching ? 'open' : 'closed'}
        isOpen={launching}
        repositories={repositories}
        onClose={() => setLaunching(false)}
      />
    </Page>
  );
}

interface LaunchSheetProps {
  isOpen: boolean;
  repositories: RepoChoice[];
  onClose(): void;
}

function LaunchSheet({ isOpen, repositories, onClose }: LaunchSheetProps) {
  const form = useForm<{ url: string; base_branch: string }>({ url: '', base_branch: '' });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/campaigns', { preserveScroll: true, onSuccess: onClose });
  };
  const repo = repositories.find((choice) => form.data.url.includes(`github.com/${choice.fullName}/`));

  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title="New campaign">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="New campaign">
        <Stack gap="lg">
          <TextField
            label="Issue"
            name="url"
            isRequired
            autoFocus
            placeholder="https://github.com/example-org/example-app/issues/12"
            description="Paste the GitHub link of an issue in one of your repositories."
            value={form.data.url}
            errorMessage={form.errors.url}
            onChange={(value) => {
              form.setData('url', value);
              form.clearErrors('url');
            }}
          />
          <TextField
            label="Base branch"
            name="base_branch"
            placeholder={repo?.defaultBranch ?? 'main'}
            description="Where the pull request goes. Leave it empty for the repository's default branch."
            value={form.data.base_branch}
            errorMessage={form.errors.base_branch}
            onChange={(value) => form.setData('base_branch', value)}
          />
          <Text variant="footnote" color="secondary">
            The PM reads the issue first and may ask you a few questions before writing the plan. Nothing is built until
            you approve the plan.
          </Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              {form.processing ? 'Reading the issue…' : 'Start campaign'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}
