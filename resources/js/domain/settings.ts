import type { IconName, SymbolHue } from '@anaya/ui';

export interface SettingsSection {
  title: string;
  subtitle: string;
  icon: IconName;
  hue: SymbolHue;
  route: string;
}

/** Each module adds its section here when it lands. */
export const settingsSections: SettingsSection[] = [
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
    title: 'Assistant',
    subtitle: 'Briefs, the limit coach and answers on WhatsApp',
    icon: 'assistant',
    hue: 'purple',
    route: '/settings/assistant',
  },
  {
    title: 'Claude',
    subtitle: 'Sign-in, billing and plan limits',
    icon: 'assistant',
    hue: 'purple',
    route: '/settings/claude',
  },
  {
    title: 'GitHub',
    subtitle: 'The gh sign-in, token scopes and rate limit',
    icon: 'branch',
    hue: 'indigo',
    route: '/settings/github',
  },
  {
    title: 'Runner',
    subtitle: 'The build host, its environments and the reaper',
    icon: 'server',
    hue: 'orange',
    route: '/settings/runner',
  },
  {
    title: 'WhatsApp',
    subtitle: 'Alerts on your phone, window reminders and a test message',
    icon: 'message',
    hue: 'teal',
    route: '/settings/whatsapp',
  },
  {
    title: 'Security alerts',
    subtitle: 'Dependabot scans and which vulnerabilities reach you',
    icon: 'security',
    hue: 'red',
    route: '/settings/vulnerabilities',
  },
  {
    title: 'Campaigns',
    subtitle: 'The issue watch, how many tasks build at once and the call cap',
    icon: 'missions',
    hue: 'purple',
    route: '/settings/campaigns',
  },
  {
    title: 'Reviews',
    subtitle: 'The approval gate and the watcher that starts reviews by itself',
    icon: 'reviews',
    hue: 'orange',
    route: '/settings/reviews',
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
