// The Navigation table of round-1 `_shared/content.md`, in its order.
import type { IconName, SymbolHue } from '@anaya/ui';

export interface Module {
  id: string;
  label: string;
  icon: IconName;
  hue: SymbolHue;
  group?: 'Engineering' | 'Life' | 'Home';
  route: string;
  badge?: number;
}

export const modules: Module[] = [
  { id: 'overview', label: 'Overview', icon: 'overview', hue: 'blue', route: '/' },
  { id: 'inbox', label: 'Inbox', icon: 'inbox', hue: 'blue', route: '/inbox', badge: 3 },
  { id: 'assistant', label: 'Assistant', icon: 'assistant', hue: 'purple', route: '/assistant' },
  { id: 'missions', label: 'Missions', icon: 'missions', hue: 'purple', group: 'Engineering', route: '/missions', badge: 3 },
  { id: 'reviews', label: 'Reviews', icon: 'reviews', hue: 'orange', group: 'Engineering', route: '/reviews', badge: 1 },
  { id: 'security', label: 'Security', icon: 'security', hue: 'red', group: 'Engineering', route: '/security', badge: 2 },
  { id: 'tasks', label: 'Tasks', icon: 'tasks', hue: 'blue', group: 'Life', route: '/tasks', badge: 4 },
  { id: 'calendar', label: 'Calendar', icon: 'calendar', hue: 'indigo', group: 'Life', route: '/calendar' },
  { id: 'notes', label: 'Notes', icon: 'notes', hue: 'yellow', group: 'Life', route: '/notes' },
  { id: 'people', label: 'People', icon: 'people', hue: 'pink', group: 'Life', route: '/people' },
  { id: 'money', label: 'Money', icon: 'money', hue: 'mint', group: 'Life', route: '/money' },
  { id: 'mail', label: 'Mail', icon: 'mail', hue: 'blue', group: 'Life', route: '/mail', badge: 5 },
  { id: 'power', label: 'Power', icon: 'power', hue: 'yellow', group: 'Home', route: '/power' },
  { id: 'internet', label: 'Internet', icon: 'internet', hue: 'blue', group: 'Home', route: '/internet' },
  { id: 'car', label: 'Car', icon: 'car', hue: 'orange', group: 'Home', route: '/car' },
  { id: 'server', label: 'Server', icon: 'server', hue: 'indigo', group: 'Home', route: '/server' },
  { id: 'backups', label: 'Backups', icon: 'backups', hue: 'green', group: 'Home', route: '/backups' },
  { id: 'settings', label: 'Settings', icon: 'settings', hue: 'gray', route: '/settings' },
];
