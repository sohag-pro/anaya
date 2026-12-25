import { Head, router, usePage } from '@inertiajs/react';
import { Checkbox, Form, FormRow, FormSection, Page, PageHeader, Row, Select, Stack, Switch, Banner } from '@anaya/ui';
import { hoursText, parseHours } from '@/domain/mail';

interface Values {
  alerts: boolean;
  digest_hours: string;
  quiet_from: number;
  quiet_to: number;
}

interface Props {
  values: Values;
  timezone: string;
  status: string | null;
  errors: Partial<Record<keyof Values, string>>;
  [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

const hourItems = Array.from({ length: 24 }, (_, hour) => ({
  id: String(hour),
  label: `${String(hour).padStart(2, '0')}:00`,
}));

const digestChoices = [6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22];

export default function MailSettings() {
  const { values, timezone, status, errors } = usePage<Props>().props;
  const save = (data: Partial<Values>) => router.put('/settings/mail', data, keep);
  const hours = parseHours(values.digest_hours);
  const zone = timezone.replaceAll('_', ' ');

  return (
    <Page width="readable">
      <Head title="Mail settings" />
      <PageHeader title="Mail" subtitle="When mail reaches you as a notification." />
      <Stack gap="section">
        {status ? <Banner tone="success">{status}</Banner> : null}
        <Form aria-label="Alerts" validationErrors={errors}>
          <FormSection
            title="Alerts"
            footer="Urgent mail alerts at once. Bank alerts become pending expenses in Money and alert as spends."
          >
            <FormRow>
              <Switch isSelected={values.alerts} onChange={(alerts) => save({ alerts })}>
                Send mail alerts and digests
              </Switch>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Digest" validationErrors={errors}>
          <FormSection title="Digest" footer={`Mail worth knowing that hasn't reached you, sent at these hours in ${zone}.`}>
            <FormRow>
              <Row gap="md" wrap>
                {digestChoices.map((hour) => (
                  <Checkbox
                    key={hour}
                    isSelected={hours.includes(hour)}
                    onChange={(on) =>
                      save({ digest_hours: hoursText(on ? [...hours, hour] : hours.filter((value) => value !== hour)) })
                    }
                  >
                    {`${String(hour).padStart(2, '0')}:00`}
                  </Checkbox>
                ))}
              </Row>
            </FormRow>
          </FormSection>
        </Form>
        <Form aria-label="Quiet hours" validationErrors={errors}>
          <FormSection
            title="Quiet hours"
            footer="Urgent mail waits for the next digest during these hours. Pick the same hour twice to turn quiet hours off."
          >
            <FormRow>
              <Select
                label="From"
                name="quiet_from"
                items={hourItems}
                selectedKey={String(values.quiet_from)}
                errorMessage={errors.quiet_from}
                onSelectionChange={(key) => key && save({ quiet_from: Number(key) })}
              />
            </FormRow>
            <FormRow>
              <Select
                label="Until"
                name="quiet_to"
                items={hourItems}
                selectedKey={String(values.quiet_to)}
                errorMessage={errors.quiet_to}
                onSelectionChange={(key) => key && save({ quiet_to: Number(key) })}
              />
            </FormRow>
          </FormSection>
        </Form>
      </Stack>
    </Page>
  );
}
