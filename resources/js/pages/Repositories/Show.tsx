import { useState, type FormEvent } from 'react';
import { Head, router, useForm, usePage } from '@inertiajs/react';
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
  Page,
  PageHeader,
  Row,
  Section,
  Select,
  Sheet,
  Stack,
  StatusLabel,
  Switch,
  Text,
  TextField,
} from '@anaya/ui';
import {
  autoComments,
  autoTrust,
  cliTrustLabel,
  factsLine,
  githubProblem,
  issueCommentsLabel,
  lessonSource,
  listOf,
  repoState,
  type GithubSummary,
  type Lesson,
  type Repository,
} from '@/domain/repositories';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';
import { armLabel, envTone, type Panel } from '@/domain/runner';
import { EnvironmentActions, RunRow, environmentSubtitle } from '@/patterns/RunnerParts';

interface Props {
  repository: Repository;
  lessons: Lesson[];
  roots: string[];
  github: GithubSummary;
  runner: Panel;
  status: string | null;
  error: string | null;
  errors: Partial<Record<'local_path' | 'issue_comments' | 'cli_trust', string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function RepositoryShow() {
  useLive(['repositories', 'runner']);
  const { repository: repo, lessons, roots, github, runner, status, error, errors } = usePage<Props>().props;
  const [removing, setRemoving] = useState(false);
  const state = repoState(repo);
  const problem = githubProblem(github);
  const save = (data: Record<string, string | boolean | null>) => router.put(`/repositories/${repo.id}`, data, keep);

  const commentItems = [
    { id: 'auto', label: `Automatic: ${issueCommentsLabel[autoComments(repo)]}` },
    ...(['milestones', 'minimal', 'off'] as const).map((id) => ({ id, label: issueCommentsLabel[id] })),
  ];
  const trustItems = [
    { id: 'default', label: `Automatic: ${cliTrustLabel[autoTrust(repo)]}` },
    ...(['auto', 'approval', 'off'] as const).map((id) => ({ id, label: cliTrustLabel[id] })),
  ];

  return (
    <Page width="readable">
      <Head title={repo.fullName} />
      <PageHeader
        title={repo.fullName}
        subtitle={factsLine(repo)}
        actions={
          <MenuTrigger>
            <Button variant="plain" icon="ellipsis" label={`More for ${repo.fullName}`} />
            <Menu>
              <MenuItem id="github" label="Open on GitHub" icon="arrow-up-right" onAction={() => window.open(repo.url, '_blank', 'noopener')} />
              <MenuItem id="all" label="All repositories" icon="branch" onAction={() => router.visit('/repositories')} />
              <MenuItem id="remove" label="Remove from the list" destructive onAction={() => setRemoving(true)} />
            </Menu>
          </MenuTrigger>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {problem ? (
          <Banner tone="warning" action={<Link href="/settings/github">Open GitHub settings</Link>}>
            {problem}
          </Banner>
        ) : null}
        <Stack gap="xs">
          <Row gap="sm" align="center" wrap>
            <StatusLabel tone={state.tone} label={state.label} />
            {repo.syncedAt ? (
              <Text variant="footnote" color="secondary">{`Facts from GitHub ${formatRelative(repo.syncedAt)}`}</Text>
            ) : null}
          </Row>
          {repo.description ? <Text>{repo.description}</Text> : null}
        </Stack>

        <Form aria-label="Use">
          <FormSection
            title="Use"
            footer={
              repo.canPush
                ? 'Reviews and Missions only work on repositories that are on. Auto review picks up new pull requests by itself.'
                : 'Your GitHub account can only read this repository, so Reviews and Missions leave it alone.'
            }
          >
            <FormRow>
              <Switch isSelected={repo.enabled} onChange={(enabled) => save({ enabled })}>
                Reviews and Missions may use it
              </Switch>
            </FormRow>
            <FormRow>
              <Switch
                isSelected={repo.autoReview}
                isDisabled={!repo.enabled}
                onChange={(auto_review) => save({ auto_review })}
              >
                Review new pull requests by themselves
              </Switch>
            </FormRow>
          </FormSection>
        </Form>

        <CheckoutForm repo={repo} roots={roots} error={errors.local_path} />

        <RunnerSection repo={repo} panel={runner} />

        <Form aria-label="Behaviour" validationErrors={errors}>
          <FormSection
            title="Behaviour"
            footer="Automatic follows the visibility: private and internal repositories get milestone comments and run commands on their own; public or unknown ones say less and ask first."
          >
            <FormRow>
              <Select
                label="Issue comments"
                name="issue_comments"
                items={commentItems}
                selectedKey={repo.issueComments ?? 'auto'}
                errorMessage={errors.issue_comments}
                onSelectionChange={(key) => key && save({ issue_comments: key === 'auto' ? null : key })}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Shell commands"
                name="cli_trust"
                items={trustItems}
                selectedKey={repo.cliTrust ?? 'default'}
                errorMessage={errors.cli_trust}
                onSelectionChange={(key) => key && save({ cli_trust: key === 'default' ? null : key })}
              />
            </FormRow>
          </FormSection>
        </Form>

        <Section title="Lessons" count={lessons.length}>
          {lessons.length ? (
            <List>
              {lessons.map((lesson) => (
                <ListRow
                  key={lesson.id}
                  title={lesson.text}
                  subtitle={[lessonSource(lesson.source), lesson.hits === 1 ? 'Seen once' : `Seen ${lesson.hits} times`, formatRelative(lesson.updatedAt)].join(' · ')}
                  trailing={
                    <Button
                      variant="plain"
                      icon="trash"
                      label="Remove this lesson"
                      onPress={() => router.delete(`/repositories/${repo.id}/lessons/${lesson.id}`, keep)}
                    />
                  }
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">No lessons yet. What a mission learns here is kept and fed to the next one.</Text>
          )}
        </Section>
      </Stack>

      <Sheet isOpen={removing} onOpenChange={setRemoving} title={`Remove ${repo.fullName}?`}>
        <Stack gap="lg">
          <Text>
            Its lessons go too. Nothing changes on GitHub, and the next sync adds it back while your account can push to it.
          </Text>
          <FormRow variant="actions">
            <Button variant="plain" onPress={() => setRemoving(false)}>
              Cancel
            </Button>
            <Button variant="primary" tone="critical" onPress={() => router.delete(`/repositories/${repo.id}`)}>
              Remove
            </Button>
          </FormRow>
        </Stack>
      </Sheet>
    </Page>
  );
}

function RunnerSection({ repo, panel }: { repo: Repository; panel: Panel }) {
  const env = panel.environment;
  const build = () => router.post(`/repositories/${repo.id}/runner`, {}, keep);
  return (
    <Section title="Build environment" link={{ label: 'Runner settings', href: '/settings/runner' }}>
      <Stack gap="md">
        {!panel.enabled ? (
          <Text color="secondary">The runner is off. Its commands and builds run once it is set up.</Text>
        ) : !repo.localPath ? (
          <Text color="secondary">Set the local checkout first: the environment is built from it.</Text>
        ) : null}
        {env ? (
          <List>
            <ListRow
              leading={<StatusLabel tone={envTone[env.state]} label={env.stateLabel} />}
              title={env.project}
              subtitle={env.lastError ?? environmentSubtitle(env)}
              trailing={
                panel.enabled ? (
                  <EnvironmentActions
                    env={env}
                    onAction={(action) => router.post(`/runner/environments/${env.id}/${action}`, {}, keep)}
                  />
                ) : undefined
              }
            />
            {panel.runs.map((run) => (
              <RunRow key={run.id} run={run} />
            ))}
          </List>
        ) : panel.enabled && repo.localPath ? (
          <Row controls>
            <Button variant="tinted" onPress={build}>
              {armLabel('none')}
            </Button>
            <Text variant="footnote" color="secondary">
              A container environment on the runner, made from the repository's stack.
            </Text>
          </Row>
        ) : null}
      </Stack>
    </Section>
  );
}

function CheckoutForm({ repo, roots, error }: { repo: Repository; roots: string[]; error?: string }) {
  const form = useForm<{ local_path: string }>({ local_path: repo.localPath ?? '' });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.put(`/repositories/${repo.id}`, keep);
  };
  const footer = roots.length
    ? `It must be a git checkout under ${listOf(roots)}.`
    : 'None of the allowed roots in REPOSITORY_ROOTS exist on this machine yet.';
  return (
    <Form onSubmit={submit} validationErrors={form.errors} aria-label="Local checkout">
      <FormSection title="Local checkout" footer={footer}>
        <FormRow>
          <TextField
            label="Path"
            name="local_path"
            placeholder="/home/you/Code/example-app"
            value={form.data.local_path}
            errorMessage={form.errors.local_path ?? error}
            onChange={(value) => {
              form.setData('local_path', value);
              form.clearErrors('local_path');
            }}
          />
        </FormRow>
        <FormRow variant="actions">
          {repo.localPath ? (
            <Button
              variant="plain"
              onPress={() => {
                form.setData('local_path', '');
                router.put(`/repositories/${repo.id}`, { local_path: null }, keep);
              }}
            >
              Forget the checkout
            </Button>
          ) : null}
          <Button variant="primary" type="submit" isPending={form.processing}>
            Save path
          </Button>
        </FormRow>
      </FormSection>
    </Form>
  );
}
