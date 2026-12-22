import { createContext, useContext } from 'react';

export interface TabBarContext {
  currentItemId: string;
}

export const TabBarReactContext = createContext<TabBarContext | null>(null);

export function useTabBar(): TabBarContext {
  const context = useContext(TabBarReactContext);
  if (!context) throw new Error('Tab must be rendered inside a TabBar.');
  return context;
}
