import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Page, PageHeader, Section, Stack, Switch, Text } from '@anaya/ui';

interface Props {
  configured: boolean;
  settings: { briefs: boolean; coach: boolean; whatsapp: boolean };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

export default function AssistantSettings() {
  const { configured, settings, status, error } = usePage<Props>().props;
  const save = (changes: Partial<Props['settings']>) => router.put('/settings/assistant', changes, keep);

  return (
    <Page width="readable">
      <Head title="Assistant · Settings" />
      <PageHeader title="Assistant" subtitle="Briefs, the limit coach and answers to what you write on WhatsApp." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {configured ? null : (
          <Banner tone="info">
            No model is set up. Briefs and the limit coach still work; questions and WhatsApp answers need an OpenRouter
            or Anthropic key on the server.
          </Banner>
        )}

        <Section title="Briefs">
          <Switch
            isSelected={settings.briefs}
            onChange={(value) => save({ briefs: value })}
            description="A morning brief at 10:00 and an evening brief at 17:00 on weekdays, in your timezone, as a notification and a message here."
          >
            Send briefs
          </Switch>
        </Section>

        <Section title="Claude limits">
          <Switch
            isSelected={settings.coach}
            onChange={(value) => save({ coach: value })}
            description="A warning when a Claude limit passes 85% or is on pace to run out, again at 95%, and when it is used up. Once per level and cycle."
          >
            Limit coach
          </Switch>
        </Section>

        <Section title="WhatsApp">
          <Stack gap="md">
            <Switch
              isSelected={settings.whatsapp}
              onChange={(value) => save({ whatsapp: value })}
              description="Anything you write to the Anaya number that is not a command goes to the Assistant, and the answer comes back in the chat."
            >
              Answer on WhatsApp
            </Switch>
            <Text variant="footnote" color="secondary">
              Code, stack traces and secrets are never sent to a model. Personal details are hidden first.
            </Text>
          </Stack>
        </Section>
      </Stack>
    </Page>
  );
}
