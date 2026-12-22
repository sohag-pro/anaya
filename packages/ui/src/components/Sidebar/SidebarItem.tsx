import type { ReactNode } from 'react';
import { Link as AriaLink } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import { Text } from '../Text/Text';
import { useSidebar } from './sidebar-context';

export interface SidebarItemProps {
  id: string;
  icon: IconName;
  label: string;
  /** A `Badge`, pinned to the inline end. */
  badge?: ReactNode;
  href: string;
  /** Anything after the badge, such as a disclosure arrow. */
  trailing?: ReactNode;
}

export function SidebarItem({ id, icon, label, badge, href, trailing }: SidebarItemProps) {
  const { currentItemId } = useSidebar();
  return (
    <li>
      <AriaLink className="a-sidebar-item" href={href} aria-current={id === currentItemId ? 'page' : undefined}>
        <Icon name={icon} />
        <span className="a-sidebar-item-label">
          <Text>{label}</Text>
        </span>
        {badge && <span className="a-sidebar-item-badge">{badge}</span>}
        {trailing && <span className="a-sidebar-item-trailing">{trailing}</span>}
      </AriaLink>
    </li>
  );
}
