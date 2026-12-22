import type { ReactNode } from 'react';
import { gaps, type Gap } from './gap';

export interface RowProps {
  gap?: Gap;
  align?: 'start' | 'center' | 'end' | 'baseline' | 'stretch';
  justify?: 'start' | 'center' | 'end' | 'between';
  wrap?: boolean;
  /** Keeps each item whole and wraps the row when they do not fit, with this gap between the lines. */
  wrapAfter?: Gap;
  /** The row holds neighbouring controls: the gap is at least `sm` and button hit areas stop at the gap. */
  controls?: boolean;
  as?: 'div' | 'section' | 'ul' | 'ol';
  children: ReactNode;
}

export function Row({ gap = 'sm', align = 'center', justify = 'start', wrap = false, wrapAfter, controls = false, as: Tag = 'div', children }: RowProps) {
  const role = Tag === 'ul' || Tag === 'ol' ? 'list' : undefined;
  return (
    <Tag
      className="a-row"
      data-gap={gap}
      data-align={align}
      data-justify={justify}
      data-wrap={wrap}
      data-wrap-after={wrapAfter}
      data-controls={controls || undefined}
      role={role}
    >
      {children}
    </Tag>
  );
}

Row.options = { gap: gaps };
