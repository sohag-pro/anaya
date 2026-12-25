import { useState } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, List, ListRow, Page, PageHeader, Row, Section, Stack, StatusLabel, Switch, Text } from '@anaya/ui';
import { windowLine, type WaWindow } from '@/domain/whatsapp';

interface Props {
  configured: boolean;
  missing: string[];
  owner: string | null;
  webhookUrl: string;
  template: { name: string; lang: string };
  reminderLeads: number[];
  retentionDays: number;
  window: WaWindow;
  settings: { enabled: boolean; window_reminders: boolean };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

function days(count: number): string {
  return count === 1 ? '1 day' : `${count} days`;
}

function leadsText(leads: number[]): string {
  if (!leads.length) return 'No reminder times are set.';
  return `Reminders come ${leads.map((lead) => `${lead}`).join(' and ')} minutes before it closes.`;
}

export default function WhatsAppSettings() {
  const { configured, missing, owner, webhookUrl, template, reminderLeads, retentionDays, window, settings, status, error } =
    usePage<Props>().props;
  const [sending, setSending] = useState(false);
  const state = windowLine(window);
  const save = (changes: Partial<Props['settings']>) => router.put('/settings/whatsapp', changes, keep);

  const sendTest = () =>
    router.post('/settings/whatsapp/test', {}, { ...keep, onStart: () => setSending(true), onFinish: () => setSending(false) });

  return (
    <Page width="readable">
      <Head title="WhatsApp · Settings" />
      <PageHeader title="WhatsApp" subtitle="Alerts and button cards on your phone, and what you send back." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}

        <Section title="Setup">
          <Stack gap="md">
            <List>
              <ListRow
                title={
                  <StatusLabel
                    tone={configured ? 'success' : 'neutral'}
                    label={configured ? 'Set up' : 'Not set up'}
                  />
                }
                subtitle={configured ? `Talking to ${owner ?? 'your number'}` : `Still blank: ${missing.join(', ')}`}
              />
              <ListRow title="Webhook address" subtitle={webhookUrl} />
              <ListRow title="Template outside the window" subtitle={`${template.name} (${template.lang})`} />
              <ListRow title={<StatusLabel tone={state.tone} label={state.label} />} subtitle="The 24 hour window" />
            </List>
            <Row>
              <Button variant="tinted" isDisabled={!configured} isPending={sending} onPress={sendTest}>
                Send a test message
              </Button>
            </Row>
          </Stack>
        </Section>

        <Section title="Alerts">
          <Stack gap="md">
            <Switch
              isSelected={settings.enabled}
              onChange={(value) => save({ enabled: value })}
              description="Other modules send alerts and cards here. Off keeps everything in the browser."
            >
              WhatsApp alerts
            </Switch>
            <Switch
              isSelected={settings.window_reminders}
              onChange={(value) => save({ window_reminders: value })}
              description={leadsText(reminderLeads)}
            >
              Remind me before the window closes
            </Switch>
          </Stack>
        </Section>

        <Section title="Keeping messages">
          <Text color="secondary">
            {`Messages and voice notes are kept for ${days(retentionDays)}, then deleted. Set WHATSAPP_RETENTION_DAYS on the server to change this.`}
          </Text>
        </Section>
      </Stack>
    </Page>
  );
}
