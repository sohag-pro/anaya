import { Timeline } from '@anaya/ui';
import type { ActivityItem } from '../content/overview';

export function ActivityList({ items }: { items: ActivityItem[] }) {
  return <Timeline events={items} />;
}
