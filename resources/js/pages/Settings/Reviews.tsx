import { Head, router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  Form,
  FormRow,
  FormSection,
  Icon,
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
  ageItems,
  dailyItems,
  debounceItems,
  runLabel,
  runLine,
  runTone,
  runningItems,
  withValue,
  type WatcherRun,
  type WatcherValues,
} from '@/domain/watcher';
import { formatRelative } from '@/lib/format';
import { useLive } from '@/lib/live';

interface Props {
  settings: { approval_gate: boolean };
  watcher: WatcherValues;
  watched: { id: number; fullName: string }[];
  runs: WatcherRun[];
  status: string | null;
  error: string | null;
  errors: Partial<Record<keyof WatcherValues, string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function ReviewSettings() {
  useLive(['reviews']);
  const { settings, watcher, watched, runs, status, error, errors } = usePage<Props>().props;
  const save = (changes: Partial<Props['settings']>) => router.put('/settings/reviews', changes, keep);
  const saveWatcher = (changes: Partial<WatcherValues>) => router.put('/settings/watcher', changes, keep);
  const number = (name: keyof WatcherValues) => (key: string | number | null) =>
    key !== null && saveWatcher({ [name]: Number(key) });

  return (
    <Page width="readable">
      <Head title="Review settings" />
      <PageHeader
        title="Reviews"
        subtitle="How pull request reviews start."
        actions={
          <Button variant="plain" icon="assistant" onPress={() => router.visit('/reviews/prompts')}>
            Prompts
          </Button>
        }
      />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        <Form aria-label="Approval">
          <FormSection
            title="Approval"
            footer="With the gate on, a review waits for you before anything goes to Claude, unless you start it yourself and choose to start now."
          >
            <FormRow>
              <Switch isSelected={settings.approval_gate} onChange={(approval_gate) => save({ approval_gate })}>
                Reviews wait for my approval
              </Switch>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Watcher" validationErrors={errors}>
          <FormSection
            title="Watcher"
            footer="Every five minutes the watcher reads the open pull requests of repositories set to auto review and starts a review for each new push. A push that lands while a review waits for approval replaces it."
          >
            <FormRow>
              <Switch isSelected={watcher.enabled} onChange={(enabled) => saveWatcher({ enabled })}>
                Start reviews for new pull requests by themselves
              </Switch>
            </FormRow>
            <FormRow>
              <Switch
                isSelected={watcher.skip_drafts}
                isDisabled={!watcher.enabled}
                onChange={(skip_drafts) => saveWatcher({ skip_drafts })}
              >
                Leave draft pull requests alone
              </Switch>
            </FormRow>
            <FormRow>
              <Select
                label="Pick up pull requests"
                name="max_age_days"
                items={withValue(ageItems, watcher.max_age_days, (days) => `Opened in the last ${days} days`)}
                selectedKey={String(watcher.max_age_days)}
                isDisabled={!watcher.enabled}
                errorMessage={errors.max_age_days}
                onSelectionChange={number('max_age_days')}
              />
            </FormRow>
            <FormRow>
              <Select
                label="After a review, for the same pull request"
                name="debounce_minutes"
                items={withValue(
                  debounceItems,
                  watcher.debounce_minutes,
                  (minutes) => `Wait ${minutes} minutes between reviews`,
                )}
                selectedKey={String(watcher.debounce_minutes)}
                isDisabled={!watcher.enabled}
                errorMessage={errors.debounce_minutes}
                onSelectionChange={number('debounce_minutes')}
              />
            </FormRow>
            <FormRow variant="actions">
              <Button
                variant="tinted"
                icon="refresh"
                isDisabled={!watcher.enabled}
                onPress={() => router.post('/settings/reviews/check', {}, keep)}
              >
                Check now
              </Button>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Limits" validationErrors={errors}>
          <FormSection
            title="Limits without the gate"
            footer={
              settings.approval_gate
                ? 'The gate is on, so pickups only wait for you and these limits don’t apply.'
                : 'With the gate off, the watcher also holds back while Claude’s plan window is nearly used up.'
            }
          >
            <FormRow>
              <Select
                label="Run at most"
                name="max_running"
                items={withValue(runningItems, watcher.max_running, (count) => `${count} reviews at once`)}
                selectedKey={String(watcher.max_running)}
                isDisabled={!watcher.enabled || settings.approval_gate}
                errorMessage={errors.max_running}
                onSelectionChange={number('max_running')}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Start at most"
                name="daily_cap"
                items={withValue(dailyItems, watcher.daily_cap, (count) => `${count} reviews a day`)}
                selectedKey={String(watcher.daily_cap)}
                isDisabled={!watcher.enabled || settings.approval_gate}
                errorMessage={errors.daily_cap}
                onSelectionChange={number('daily_cap')}
              />
            </FormRow>
          </FormSection>
        </Form>
        <Section title="Watched repositories" count={watched.length}>
          {watched.length ? (
            <List>
              {watched.map((repo) => (
                <ListRow
                  key={repo.id}
                  leading={<Symbol icon="branch" hue="indigo" />}
                  title={repo.fullName}
                  trailing={<Icon name="chevron-right" />}
                  onPress={() => router.visit(`/repositories/${repo.id}`)}
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">
              No repository is set to auto review. Open one under Repositories and turn on Review new pull requests by
              themselves.
            </Text>
          )}
        </Section>
        <Section title="Recent looks" count={runs.length}>
          {runs.length ? (
            <List>
              {runs.map((run) => (
                <ListRow
                  key={run.id}
                  title={formatRelative(run.startedAt)}
                  subtitle={
                    <Stack gap="xs">
                      <Text variant="footnote" color="secondary">
                        {runLine(run)}
                      </Text>
                      {run.note ? <Text variant="footnote">{run.note}</Text> : null}
                    </Stack>
                  }
                  trailing={
                    <Row gap="sm" align="center">
                      <StatusLabel tone={runTone(run)} label={runLabel(run)} />
                    </Row>
                  }
                />
              ))}
            </List>
          ) : (
            <Text color="secondary">The watcher hasn't looked yet.</Text>
          )}
        </Section>
      </Stack>
    </Page>
  );
}
