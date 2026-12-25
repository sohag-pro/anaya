import type { ReactNode } from 'react';

export const pageWidths = ['full', 'readable', 'narrow'] as const;
export type PageWidth = (typeof pageWidths)[number];

export interface PageProps {
  /** `full` for app screens, `readable` for long text, `narrow` for a single form such as sign-in. */
  width?: PageWidth;
  children: ReactNode;
}

export function Page({ width = 'full', children }: PageProps) {
  return (
    <div className="a-page" data-width={width}>
      {children}
    </div>
  );
}

Page.options = { width: pageWidths } as const;
