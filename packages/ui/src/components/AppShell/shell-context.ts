import { createContext, useContext } from 'react';
import type { AnnounceFn } from '../../live-region';

/** The size class the shell lays out for. Medium keeps the sidebar; only compact swaps it for the tab bar. */
export type ShellDensity = 'regular' | 'medium' | 'compact';

/** What every piece of chrome reads from the shell. The shell is the one source of the density. */
export interface ShellContext {
  densityComputed: ShellDensity;
  /** Portal target for menus, tooltips and popovers. Null until the shell has mounted. */
  overlayPopover: HTMLElement | null;
  /** Portal target for sheets and alerts. Null until the shell has mounted. */
  overlayModal: HTMLElement | null;
  /** The element that scrolls under the floating chrome. Null until the shell has mounted. */
  scrollRoot: HTMLElement | null;
  /** The shell's polite live region. Throttled to `--live-throttle` per source. */
  live: AnnounceFn;
}

export const ShellReactContext = createContext<ShellContext | null>(null);

export function useShell(): ShellContext {
  const shell = useContext(ShellReactContext);
  if (!shell) throw new Error('useShell needs an AppShell above it.');
  return shell;
}

/** Like `useShell`, but returns null outside a shell, for pieces that also work on their own. */
export function useShellOptional(): ShellContext | null {
  return useContext(ShellReactContext);
}
