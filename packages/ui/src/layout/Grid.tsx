import type { ReactNode } from 'react';
import type { Gap } from './Page';

export interface GridProps {
  min?: 'sm' | 'md' | 'lg';
  gap?: Gap;
  children: ReactNode;
}

export function Grid({ min = 'md', gap = 'grid', children }: GridProps) {
  return (
    <div className="a-grid" data-min={min} data-gap={gap}>
      {children}
    </div>
  );
}

Grid.options = { min: ['sm', 'md', 'lg'] as const };
