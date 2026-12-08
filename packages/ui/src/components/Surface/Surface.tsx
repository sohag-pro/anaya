import type { ReactNode } from 'react';

export const materials = ['clear', 'regular', 'thick', 'inset', 'solid'] as const;
export type Material = (typeof materials)[number];

export interface SurfaceProps {
  material?: Material;
  as?: 'div' | 'section' | 'article';
  children: ReactNode;
}

export function Surface({ material = 'regular', as: Tag = 'div', children }: SurfaceProps) {
  return <Tag className="a-surface" data-material={material}>{children}</Tag>;
}

Surface.options = { material: materials };
