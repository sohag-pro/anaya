import type { ReactNode } from 'react';
import { gaps, type Gap } from './Page';

export interface RowProps {
  gap?: Gap;
  align?: 'start' | 'center' | 'end' | 'baseline' | 'stretch';
  justify?: 'start' | 'center' | 'end' | 'between';
  wrap?: boolean;
  as?: 'div' | 'section' | 'ul' | 'ol';
  children: ReactNode;
}

export function Row({ gap = 'sm', align = 'center', justify = 'start', wrap = false, as: Tag = 'div', children }: RowProps) {
  const role = Tag === 'ul' || Tag === 'ol' ? 'list' : undefined;
  return (
    <Tag className="a-row" data-gap={gap} data-align={align} data-justify={justify} data-wrap={wrap} role={role}>
      {children}
    </Tag>
  );
}

Row.options = { gap: gaps };
