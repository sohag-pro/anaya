import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, Form, FormRow, FormSection, Page, PageHeader, Select, Stack, Switch } from '@anaya/ui';
import { ageItems, capItems, laneItems, roundItems, type CampaignSettings } from '@/domain/campaigns';
import { withValue } from '@/domain/watcher';

interface Props {
  settings: CampaignSettings;
  runner: boolean;
  status: string | null;
  error: string | null;
  errors: Partial<Record<keyof CampaignSettings, string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function CampaignSettingsPage() {
  const { settings, runner, status, error, errors } = usePage<Props>().props;
  const save = (changes: Partial<CampaignSettings>) => router.put('/settings/campaigns', changes, keep);
  const number = (name: keyof CampaignSettings) => (key: string | number | null) =>
    key !== null && save({ [name]: Number(key) });

  return (
    <Page width="readable">
      <Head title="Campaign settings" />
      <PageHeader title="Campaigns" subtitle="How campaigns start, how many run at once and what they may spend." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {!runner ? (
          <Banner tone="info">Engineers build on the runner, which is off on this server. Planning still works.</Banner>
        ) : null}
        <Form aria-label="Issue watch" validationErrors={errors}>
          <FormSection
            title="Issue watch"
            footer="Every five minutes Anaya reads the open issues assigned to you in your repositories and proposes a campaign for each new one. Nothing starts until you engage it."
          >
            <FormRow>
              <Switch isSelected={settings.issue_watch} onChange={(issue_watch) => save({ issue_watch })}>
                Propose campaigns for issues assigned to me
              </Switch>
            </FormRow>
            <FormRow>
              <Select
                label="Pick up issues"
                name="issue_max_age_days"
                items={withValue(ageItems, settings.issue_max_age_days, (days) => `Opened in the last ${days} days`)}
                selectedKey={String(settings.issue_max_age_days)}
                isDisabled={!settings.issue_watch}
                errorMessage={errors.issue_max_age_days}
                onSelectionChange={number('issue_max_age_days')}
              />
            </FormRow>
            <FormRow variant="actions">
              <Button
                variant="tinted"
                icon="refresh"
                isDisabled={!settings.issue_watch}
                onPress={() => router.post('/settings/campaigns/watch', {}, keep)}
              >
                Look now
              </Button>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Limits" validationErrors={errors}>
          <FormSection
            title="Limits"
            footer="Each campaign stops and asks you before it makes more Claude calls than its cap. You can raise one campaign's cap from its page."
          >
            <FormRow>
              <Select
                label="Build at most"
                name="max_lanes"
                items={withValue(laneItems, settings.max_lanes, (count) => `${count} tasks at once`)}
                selectedKey={String(settings.max_lanes)}
                errorMessage={errors.max_lanes}
                onSelectionChange={number('max_lanes')}
              />
            </FormRow>
            <FormRow>
              <Select
                label="New campaigns may make"
                name="calls_cap"
                items={withValue(capItems, settings.calls_cap, (count) => `${count} Claude calls`)}
                selectedKey={String(settings.calls_cap)}
                errorMessage={errors.calls_cap}
                onSelectionChange={number('calls_cap')}
              />
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Reviewer feedback" validationErrors={errors}>
          <FormSection
            title="Reviewer feedback"
            footer="After the pull request is open, Anaya reads new review comments, fixes what asks for code and answers the rest. Past this many rounds it waits for you."
          >
            <FormRow>
              <Select
                label="Act on feedback"
                name="feedback_auto_rounds"
                items={withValue(
                  roundItems,
                  settings.feedback_auto_rounds,
                  (count) => `Up to ${count} times by itself`,
                )}
                selectedKey={String(settings.feedback_auto_rounds)}
                errorMessage={errors.feedback_auto_rounds}
                onSelectionChange={number('feedback_auto_rounds')}
              />
            </FormRow>
          </FormSection>
        </Form>
      </Stack>
    </Page>
  );
}
