import type { ReactNode } from 'react';

export const gaps = ['2xs', 'xs', 'sm', 'md', 'lg', 'xl', '2xl', 'section', 'grid'] as const;
export type Gap = (typeof gaps)[number];

export function Page({ children }: { children: ReactNode }) {
  return <div className="a-page">{children}</div>;
}

Page.options = {};
