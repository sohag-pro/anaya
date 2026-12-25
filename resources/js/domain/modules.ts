import type { IconName, SymbolHue } from '@anaya/ui';

export type ModuleGroup = 'Engineering' | 'Life' | 'Home';

export interface Module {
  id: string;
  label: string;
  icon: IconName;
  hue: SymbolHue;
  group?: ModuleGroup;
  route: string;
  /** What the sidebar count means, read after the number by screen readers. Set when the server shares a count. */
  badge?: string;
  /** Off until the module is built, or when a fork does not want it. */
  enabled: boolean;
}

// One entry per module, in sidebar order (design doc §8.2, names from §5.12).
export const modules: Module[] = [
  { id: 'overview', label: 'Overview', icon: 'overview', hue: 'blue', route: '/', enabled: true },
  {
    id: 'inbox',
    label: 'Inbox',
    icon: 'inbox',
    hue: 'blue',
    route: '/inbox',
    badge: 'waiting for you',
    enabled: true,
  },
  { id: 'assistant', label: 'Assistant', icon: 'assistant', hue: 'purple', route: '/assistant', enabled: true },
  {
    id: 'campaigns',
    label: 'Campaigns',
    icon: 'missions',
    hue: 'purple',
    group: 'Engineering',
    route: '/campaigns',
    badge: 'waiting for you',
    enabled: true,
  },
  {
    id: 'reviews',
    label: 'Reviews',
    icon: 'reviews',
    hue: 'orange',
    group: 'Engineering',
    route: '/reviews',
    badge: 'waiting for you',
    enabled: true,
  },
  {
    id: 'security',
    label: 'Security',
    icon: 'security',
    hue: 'red',
    group: 'Engineering',
    route: '/security',
    badge: 'to look at',
    enabled: true,
  },
  {
    id: 'repositories',
    label: 'Repositories',
    icon: 'branch',
    hue: 'indigo',
    group: 'Engineering',
    route: '/repositories',
    enabled: true,
  },
  {
    id: 'tasks',
    label: 'Tasks',
    icon: 'tasks',
    hue: 'blue',
    group: 'Life',
    route: '/tasks',
    badge: 'waiting',
    enabled: true,
  },
  {
    id: 'calendar',
    label: 'Calendar',
    icon: 'calendar',
    hue: 'indigo',
    group: 'Life',
    route: '/calendar',
    enabled: true,
  },
  {
    id: 'notes',
    label: 'Notes',
    icon: 'notes',
    hue: 'yellow',
    group: 'Life',
    route: '/notes',
    badge: 'failed',
    enabled: true,
  },
  {
    id: 'people',
    label: 'People',
    icon: 'people',
    hue: 'pink',
    group: 'Life',
    route: '/people',
    badge: 'overdue',
    enabled: true,
  },
  {
    id: 'money',
    label: 'Money',
    icon: 'money',
    hue: 'mint',
    group: 'Life',
    route: '/money',
    badge: 'pending',
    enabled: true,
  },
  { id: 'sms', label: 'SMS', icon: 'message', hue: 'green', group: 'Life', route: '/sms', enabled: true },
  {
    id: 'whatsapp',
    label: 'WhatsApp',
    icon: 'message',
    hue: 'teal',
    group: 'Life',
    route: '/whatsapp',
    enabled: true,
  },
  {
    id: 'mail',
    label: 'Mail',
    icon: 'mail',
    hue: 'blue',
    group: 'Life',
    route: '/mail',
    badge: 'urgent',
    enabled: true,
  },
  {
    id: 'power',
    label: 'Power',
    icon: 'power',
    hue: 'yellow',
    group: 'Home',
    route: '/power',
    enabled: true,
    badge: 'out',
  },
  {
    id: 'internet',
    label: 'Internet',
    icon: 'internet',
    hue: 'blue',
    group: 'Home',
    route: '/internet',
    badge: 'new',
    enabled: true,
  },
  {
    id: 'car',
    label: 'Car',
    icon: 'car',
    hue: 'orange',
    group: 'Home',
    route: '/car',
    badge: 'need you',
    enabled: true,
  },
  {
    id: 'server',
    label: 'Server',
    icon: 'server',
    hue: 'indigo',
    group: 'Home',
    route: '/server',
    badge: 'need you',
    enabled: true,
  },
  {
    id: 'services',
    label: 'Services',
    icon: 'services',
    hue: 'green',
    group: 'Home',
    route: '/services',
    badge: 'down',
    enabled: true,
  },
  {
    id: 'backups',
    label: 'Backups',
    icon: 'backups',
    hue: 'green',
    group: 'Home',
    route: '/backups',
    badge: 'failing',
    enabled: true,
  },
  { id: 'settings', label: 'Settings', icon: 'settings', hue: 'gray', route: '/settings', enabled: true },
];

export const enabledModules = modules.filter((module) => module.enabled);

/** The module whose route owns this path: the longest matching route prefix wins. */
export function moduleForPath(path: string): Module | undefined {
  return enabledModules
    .filter((module) =>
      module.route === '/' ? path === '/' : path === module.route || path.startsWith(`${module.route}/`),
    )
    .sort((a, b) => b.route.length - a.route.length)[0];
}

/** The phone tab bar keeps the four most used sections; the rest sit behind More (design doc §9.1). */
export const tabModuleIds = ['overview', 'inbox', 'campaigns', 'assistant'];
