import { Head, router } from '@inertiajs/react';
import { Icon, List, ListRow, Page, PageHeader, Stack, Symbol } from '@anaya/ui';
import { settingsSections as sections } from '@/domain/settings';

export default function SettingsIndex() {
  return (
    <Page width="readable">
      <Head title="Settings" />
      <Stack gap="section">
        <PageHeader title="Settings" />
        <List>
          {sections.map((section) => (
            <ListRow
              key={section.route}
              leading={<Symbol icon={section.icon} hue={section.hue} size="sm" />}
              title={section.title}
              subtitle={section.subtitle}
              trailing={<Icon name="chevron-right" />}
              onPress={() => router.visit(section.route)}
            />
          ))}
        </List>
      </Stack>
    </Page>
  );
}
