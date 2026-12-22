import type { ReactNode } from 'react';
import { Link as AriaLink } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import { useTabBar } from './tab-bar-context';

export interface TabProps {
  id: string;
  icon: IconName;
  label: string;
  /** A `Badge`, pinned to the top inline end of the icon. */
  badge?: ReactNode;
  href: string;
}

export function Tab({ id, icon, label, badge, href }: TabProps) {
  const { currentItemId } = useTabBar();
  return (
    <li className="a-tab-item">
      <AriaLink className="a-tab" href={href} aria-current={id === currentItemId ? 'page' : undefined}>
        <span className="a-tab-label">{label}</span>
        <span className="a-tab-icon">
          <Icon name={icon} />
          {badge && <span className="a-tab-badge">{badge}</span>}
        </span>
      </AriaLink>
    </li>
  );
}
