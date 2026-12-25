import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  Icon,
  Link,
  List,
  ListRow,
  Page,
  PageHeader,
  Row,
  SearchField,
  Section,
  SegmentedControl,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Symbol,
  Text,
  TextField,
  useShell,
} from '@anaya/ui';
import {
  countRepos,
  factsLine,
  filterLabel,
  filterRepos,
  githubProblem,
  repoState,
  syncLine,
  type GithubSummary,
  type LastSync,
  type RepoFilter,
  type Repository,
} from '@/domain/repositories';
import { useLive } from '@/lib/live';

interface Props {
  repositories: Repository[];
  lastSync: LastSync | null;
  github: GithubSummary;
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;
const filters: RepoFilter[] = ['all', 'ready', 'attention', 'off'];

export default function RepositoriesIndex() {
  useLive(['repositories']);
  const { repositories, lastSync, github, status, error } = usePage<Props>().props;
  const compact = useShell().densityComputed === 'compact';
  const [filter, setFilter] = useState<RepoFilter>('all');
  const [search, setSearch] = useState('');
  const [adding, setAdding] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const counts = countRepos(repositories);
  const shown = filterRepos(repositories, filter, search);
  const problem = githubProblem(github);
  const choices = filters.map((id) => ({ id, label: `${filterLabel[id]} ${counts[id]}` }));
  const pick = (key: string | number | null) => key !== null && setFilter(key as RepoFilter);
  const sync = () => {
    setSyncing(true);
    router.post('/repositories/sync', {}, { ...keep, onFinish: () => setSyncing(false) });
  };

  return (
    <Page>
      <Head title="Repositories" />
      <PageHeader
        title="Repositories"
        subtitle="The GitHub repositories Reviews and Campaigns work on, with their local checkouts."
        actions={
          <Row gap="sm" align="center">
            <Button variant="plain" icon="refresh" isPending={syncing} onPress={sync}>
              Sync
            </Button>
            <Button variant="tinted" icon="plus" onPress={() => setAdding(true)}>
              Add
            </Button>
          </Row>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {problem ? (
          <Banner tone="warning" title="GitHub needs a look" action={<Link href="/settings/github">Open GitHub settings</Link>}>
            {problem}
          </Banner>
        ) : null}
        <Section title={filterLabel[filter]} count={shown.length}>
          <Stack gap="lg">
            {compact ? (
              <Select label="Show" items={choices} selectedKey={filter} onSelectionChange={pick} />
            ) : (
              <SegmentedControl label="Filter repositories" items={choices} selectedKey={filter} onSelectionChange={pick} />
            )}
            <SearchField
              variant="inline"
              aria-label="Search repositories"
              placeholder="Search repositories"
              value={search}
              onChange={setSearch}
              onClear={() => setSearch('')}
            />
            {shown.length ? (
              <List>
                {shown.map((repo) => {
                  const state = repoState(repo);
                  return (
                    <ListRow
                      key={repo.id}
                      leading={<Symbol icon="branch" hue={repo.archived || !repo.enabled ? 'gray' : 'indigo'} />}
                      title={repo.fullName}
                      subtitle={
                        <Stack gap="xs">
                          <Text variant="footnote" color="secondary">
                            {factsLine(repo)}
                          </Text>
                          {repo.description ? <Text variant="footnote">{repo.description}</Text> : null}
                        </Stack>
                      }
                      trailing={
                        <Row gap="sm" align="center">
                          <StatusLabel tone={state.tone} label={state.label} />
                          <Icon name="chevron-right" />
                        </Row>
                      }
                      onPress={() => router.visit(`/repositories/${repo.id}`)}
                    />
                  );
                })}
              </List>
            ) : (
              <Text color="secondary">
                {repositories.length
                  ? 'No repository matches.'
                  : 'No repositories yet. Sync with GitHub to bring in the ones you can push to, or add one by name.'}
              </Text>
            )}
            <Text variant="footnote" color="secondary">
              {syncLine(lastSync)}
            </Text>
          </Stack>
        </Section>
      </Stack>
      <AddSheet key={adding ? 'open' : 'closed'} isOpen={adding} onClose={() => setAdding(false)} />
    </Page>
  );
}

function AddSheet({ isOpen, onClose }: { isOpen: boolean; onClose(): void }) {
  const form = useForm<{ repo: string }>({ repo: '' });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.post('/repositories', { preserveScroll: true, onSuccess: onClose });
  };
  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title="Add a repository">
      <Form onSubmit={submit} validationErrors={form.errors} aria-label="Add a repository">
        <Stack gap="lg">
          <TextField
            label="Repository"
            name="repo"
            isRequired
            autoFocus
            placeholder="example-org/example-app"
            description="Its owner and name, or its GitHub link. Anaya reads its facts from GitHub with gh."
            value={form.data.repo}
            errorMessage={form.errors.repo}
            onChange={(value) => {
              form.setData('repo', value);
              form.clearErrors('repo');
            }}
          />
          <FormRow variant="actions">
            <Button variant="plain" onPress={onClose}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" isPending={form.processing}>
              {form.processing ? 'Asking GitHub…' : 'Add repository'}
            </Button>
          </FormRow>
        </Stack>
      </Form>
    </Sheet>
  );
}
