import type { ReactNode } from 'react';

export const materials = ['clear', 'regular', 'thick', 'inset', 'solid'] as const;
export type Material = (typeof materials)[number];

export interface SurfaceProps {
  material?: Material;
  as?: 'div' | 'section' | 'article';
  children: ReactNode;
}

/*
 * Decision (ledger 163): a bare Surface has no padding. Padding is a container concern, so Card owns it
 * and Surface keeps the default of 0; the owner has deferred any change, and --surface-nest-inset only
 * feeds the nested radius. Blind spot: axe cannot compute contrast over a blurred backdrop, so it passes
 * every Surface. The contrast gate (test/contrast.test.ts) is the check that covers materials.
 */
export function Surface({ material = 'regular', as: Tag = 'div', children }: SurfaceProps) {
  return <Tag className="a-surface" data-material={material}>{children}</Tag>;
}

Surface.options = { material: materials };
