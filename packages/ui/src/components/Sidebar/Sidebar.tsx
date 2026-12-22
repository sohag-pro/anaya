import { useMemo, type ReactNode } from 'react';
import { useShellOptional } from '../AppShell/shell-context';
import { surfaceRoot } from '../Surface/surface-root';
import { SidebarReactContext } from './sidebar-context';

export interface SidebarProps {
  /** The logo and the sidebar toggle. */
  brand: ReactNode;
  /** `SidebarGroup`s. */
  items: ReactNode;
  /** The `id` of the `SidebarItem` that is the current page. */
  currentItemId: string;
  /**
   * Only the medium size class reads this: there the sidebar floats over the page and shows while open.
   * Regular always shows it and compact never renders it (the tab bar takes its place).
   */
  isOpen?: boolean;
  /** The landmark's accessible name. */
  label?: string;
}

export function Sidebar({ brand, items, currentItemId, isOpen = true, label = 'Main' }: SidebarProps) {
  const density = useShellOptional()?.densityComputed ?? 'regular';
  const context = useMemo(() => ({ currentItemId }), [currentItemId]);
  if (density === 'compact' || (density === 'medium' && !isOpen)) return null;
  return (
    <nav {...surfaceRoot('clear', 'a-sidebar')} aria-label={label} data-floating={density === 'medium' ? '' : undefined}>
      <SidebarReactContext.Provider value={context}>
        <div className="a-sidebar-brand">{brand}</div>
        <div className="a-sidebar-items">{items}</div>
      </SidebarReactContext.Provider>
    </nav>
  );
}

Sidebar.options = {};
