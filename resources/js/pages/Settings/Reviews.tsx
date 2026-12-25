import { Head, router, usePage } from '@inertiajs/react';
import { Banner, Button, Form, FormRow, FormSection, Page, PageHeader, Stack, Switch } from '@anaya/ui';

interface Props {
  settings: { approval_gate: boolean };
  status: string | null;
  [key: string]: unknown;
}

export default function ReviewSettings() {
  const { settings, status } = usePage<Props>().props;
  const save = (changes: Partial<Props['settings']>) => router.put('/settings/reviews', changes, { preserveScroll: true });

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
      </Stack>
    </Page>
  );
}
