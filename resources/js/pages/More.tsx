import { Head, router } from '@inertiajs/react';
import { Icon, List, ListRow, Page, PageHeader, Section, Stack, Symbol } from '@anaya/ui';
import { enabledModules, tabModuleIds } from '@/domain/modules';

/** On the phone, every section that has no tab of its own, and signing out. */
export default function More() {
  const rest = enabledModules.filter((module) => !tabModuleIds.includes(module.id));

  return (
    <Page>
      <Head title="More" />
      <Stack gap="section">
        <PageHeader title="More" />
        <List>
          {rest.map((module) => (
            <ListRow
              key={module.id}
              leading={<Symbol icon={module.icon} hue={module.hue} size="sm" />}
              title={module.label}
              trailing={<Icon name="chevron-right" />}
              onPress={() => router.visit(module.route)}
            />
          ))}
        </List>
        <Section title="Account">
          <List>
            <ListRow title="Sign out" onPress={() => router.post('/logout')} />
          </List>
        </Section>
      </Stack>
    </Page>
  );
}
