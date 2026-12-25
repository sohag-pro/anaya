import { Head, router } from '@inertiajs/react';
import { Icon, List, ListRow, Page, PageHeader, Stack, Symbol, type IconName, type SymbolHue } from '@anaya/ui';

interface SettingsSection {
  title: string;
  subtitle: string;
  icon: IconName;
  hue: SymbolHue;
  route: string;
}

/** Each module adds its section here when it lands. */
const sections: SettingsSection[] = [
  {
    title: 'General',
    subtitle: 'Timezone',
    icon: 'clock',
    hue: 'gray',
    route: '/settings/general',
  },
  {
    title: 'Appearance',
    subtitle: 'Light or dark, accent color and text size',
    icon: 'circle',
    hue: 'blue',
    route: '/settings/appearance',
  },
  {
    title: 'Notifications',
    subtitle: 'Alerts on this browser and others',
    icon: 'bell',
    hue: 'red',
    route: '/settings/notifications',
  },
  {
    title: 'Deadlines',
    subtitle: 'Calendar feeds and which events count',
    icon: 'calendar',
    hue: 'indigo',
    route: '/settings/deadlines',
  },
  {
    title: 'Money',
    subtitle: 'Categories, budgets and merchants',
    icon: 'money',
    hue: 'mint',
    route: '/settings/money',
  },
  {
    title: 'Mail',
    subtitle: 'Alerts, digest hours and quiet hours',
    icon: 'mail',
    hue: 'blue',
    route: '/settings/mail',
  },
  {
    title: 'People',
    subtitle: 'Groups and kinds of relationship',
    icon: 'people',
    hue: 'pink',
    route: '/settings/people',
  },
  {
    title: 'SMS',
    subtitle: 'Code alerts and how long messages are kept',
    icon: 'message',
    hue: 'green',
    route: '/settings/sms',
  },
  {
    title: 'GitHub',
    subtitle: 'The gh sign-in, token scopes and rate limit',
    icon: 'branch',
    hue: 'indigo',
    route: '/settings/github',
  },
  {
    title: 'Activity',
    subtitle: 'Background work and failures',
    icon: 'services',
    hue: 'gray',
    route: '/settings/activity',
  },
  {
    title: 'Security',
    subtitle: 'Sign-in methods and browsers',
    icon: 'security',
    hue: 'red',
    route: '/settings/security',
  },
];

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
