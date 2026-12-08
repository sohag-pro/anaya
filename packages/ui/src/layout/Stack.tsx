import type { ReactNode } from 'react';
import { gaps, type Gap } from './Page';

export interface StackProps {
  gap?: Gap;
  align?: 'start' | 'center' | 'end' | 'stretch';
  as?: 'div' | 'section' | 'ul' | 'ol';
  children: ReactNode;
}

export function Stack({ gap = 'md', align = 'stretch', as: Tag = 'div', children }: StackProps) {
  const role = Tag === 'ul' || Tag === 'ol' ? 'list' : undefined;
  return (
    <Tag className="a-stack" data-gap={gap} data-align={align} role={role}>
      {children}
    </Tag>
  );
}

Stack.options = { gap: gaps };
