import { Page, PageHeader, Stack } from '@anaya/ui';

export default function Home() {
  return (
    <Page>
      <Stack gap="section">
        <PageHeader title="Overview" subtitle="Anaya is running." />
      </Stack>
    </Page>
  );
}
