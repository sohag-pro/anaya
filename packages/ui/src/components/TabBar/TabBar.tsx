import { useMemo, type ReactNode } from 'react';
import { useShellOptional } from '../AppShell/shell-context';
import { surfaceRoot } from '../Surface/surface-root';
import { TabBarReactContext } from './tab-bar-context';

export interface TabBarProps {
  /** `Tab`s, in reading order. */
  items: ReactNode;
  /** The `id` of the `Tab` that is the current page. */
  currentItemId: string;
  /** The landmark's accessible name. */
  label?: string;
}

/**
 * The compact size class's navigation, floating above the content. Outside a shell it always renders. Inside one it
 * renders only at compact, where the sidebar is gone. The shell lifts it above the on-screen keyboard through its
 * `--_keyboard-inset` property, so the bar adds no viewport listener of its own. The bar does not animate (§9.5).
 */
export function TabBar({ items, currentItemId, label = 'Main' }: TabBarProps) {
  const shell = useShellOptional();
  const context = useMemo(() => ({ currentItemId }), [currentItemId]);
  if (shell && shell.densityComputed !== 'compact') return null;
  return (
    <nav {...surfaceRoot('clear', 'a-tab-bar')} aria-label={label}>
      <TabBarReactContext.Provider value={context}>
        <ul className="a-tab-bar-list">{items}</ul>
      </TabBarReactContext.Provider>
    </nav>
  );
}

TabBar.options = {};
