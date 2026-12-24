import { useMemo } from 'react';
import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, Form, FormRow, FormSection, Page, PageHeader, Select, Stack } from '@anaya/ui';

interface Props {
  values: { timezone: string };
  status: string | null;
  errors: { timezone?: string };
  [key: string]: unknown;
}

const browserZone = Intl.DateTimeFormat().resolvedOptions().timeZone;

export default function General() {
  const { values, status, errors } = usePage<Props>().props;
  const zones = useMemo(() => {
    const names = Intl.supportedValuesOf('timeZone');
    const all = names.includes('UTC') ? names : ['UTC', ...names];
    return all.map((zone) => ({
      id: zone,
      label: zone.replaceAll('_', ' '),
    }));
  }, []);

  const save = (timezone: string) => router.put('/settings/general', { timezone }, { preserveScroll: true });

  return (
    <Page width="readable">
      <Head title="General" />
      <PageHeader title="General" />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        <Form aria-label="General" validationErrors={errors}>
          <FormSection footer="Reminders, snooze times such as tomorrow at 9, and dates in notifications use this timezone.">
            <FormRow>
              <Select
                label="Timezone"
                name="timezone"
                items={zones}
                selectedKey={values.timezone}
                errorMessage={errors.timezone}
                onSelectionChange={(key) => key && save(key)}
              />
            </FormRow>
            {browserZone && browserZone !== values.timezone ? (
              <FormRow variant="actions">
                <Button variant="plain" onPress={() => save(browserZone)}>
                  Use this device's timezone ({browserZone.replaceAll('_', ' ')})
                </Button>
              </FormRow>
            ) : null}
          </FormSection>
        </Form>
      </Stack>
    </Page>
  );
}
