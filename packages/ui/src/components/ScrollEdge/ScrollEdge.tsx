import type { CSSProperties } from 'react';

export const scrollEdgeOptions = {
  // bottom, inline-start and inline-end land when AppShell publishes the scroller's client size
  position: ['top'],
} as const;

export type ScrollEdgePosition = (typeof scrollEdgeOptions.position)[number];

export interface ScrollEdgeProps {
  /** The edge of the scroll area the strip sits against. */
  position?: ScrollEdgePosition;
  /** Overrides the strip's size, for example a compact-specific height. */
  height?: string;
  /** Overrides the gradient mask. */
  mask?: string;
}

/**
 * Place it as the first child of the page content, which is inside the shell's scroller: it sticks to the top of the
 * scroller and takes no room. Consumer masks run top to bottom.
 *
 * A blurred, masked strip that fades in once the shell's scroll root has scrolled. The shell publishes
 * `--scroll-top` and its siblings; the strip reads them by inheritance and adds no listener. Outside a shell
 * nothing publishes them, so the strip stays hidden.
 */
export function ScrollEdge({ position = 'top', height, mask }: ScrollEdgeProps) {
  const style: Record<string, string> = {};
  if (height) style['--_height'] = height;
  if (mask) style['--_mask'] = mask;
  return <div className="a-scroll-edge" data-position={position} aria-hidden="true" style={style as CSSProperties} />;
}

ScrollEdge.options = scrollEdgeOptions;
