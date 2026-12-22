import { createContext, useContext } from 'react';

export interface SidebarContextValue {
  currentItemId: string;
}

export const SidebarReactContext = createContext<SidebarContextValue | null>(null);

export function useSidebar(): SidebarContextValue {
  const value = useContext(SidebarReactContext);
  if (!value) throw new Error('SidebarItem needs a Sidebar above it.');
  return value;
}
