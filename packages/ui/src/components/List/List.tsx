import type { ReactNode } from 'react';
import { surfaceRoot } from '../Surface/surface-root';

export const listDividers = ['hairline', 'none'] as const;
export type ListDividers = (typeof listDividers)[number];

export interface ListProps {
  dividers?: ListDividers;
  children: ReactNode;
}

/** An inset list of `ListRow`s. Hairlines sit between rows, never before the first or after the last. */
export function List({ dividers = 'hairline', children }: ListProps) {
  return (
    <ul {...surfaceRoot('inset', 'a-list')} role="list" data-dividers={dividers}>
      {children}
    </ul>
  );
}

List.options = { dividers: listDividers };
