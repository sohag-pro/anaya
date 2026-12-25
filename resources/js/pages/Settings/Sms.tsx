import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Page, PageHeader, Section, Stack, Switch, Text } from '@anaya/ui';

interface Props {
  configured: boolean;
  retentionDays: number;
  otpRetentionDays: number;
  settings: { otp_push: boolean };
  status: string | null;
  error: string | null;
  [key: string]: unknown;
}

const keep = { preserveScroll: true, preserveState: true } as const;

function days(count: number): string {
  return count === 1 ? '1 day' : `${count} days`;
}

export default function SmsSettings() {
  const { configured, retentionDays, otpRetentionDays, settings, status, error } = usePage<Props>().props;

  return (
    <Page width="readable">
      <Head title="SMS · Settings" />
      <PageHeader title="SMS" subtitle="Texts your phone forwards: bank SMS become expenses, codes reach your browsers." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        {error ? <Banner tone="critical">{error}</Banner> : null}
        {configured ? null : (
          <Banner tone="info">Forwarding is off until SMS_INGEST_TOKEN is set on the server.</Banner>
        )}

        <Section title="Alerts">
          <Switch
            isSelected={settings.otp_push}
            onChange={(value) => router.put('/settings/sms', { otp_push: value }, keep)}
            description="A notification with the code as soon as a one-time code arrives."
          >
            Code alerts
          </Switch>
        </Section>

        <Section title="Keeping messages">
          <Text color="secondary">
            {`Messages are kept for ${days(retentionDays)} and codes for ${days(otpRetentionDays)}, then deleted. Set SMS_RETENTION_DAYS and SMS_OTP_RETENTION_DAYS on the server to change this.`}
          </Text>
        </Section>
      </Stack>
    </Page>
  );
}
