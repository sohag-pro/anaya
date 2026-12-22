import type { SymbolHue } from '../Symbol/Symbol';
import { symbolHues } from '../Symbol/Symbol';

export const dotTones = ['neutral', 'info', 'success', 'warning', 'critical'] as const;
export type DotTone = (typeof dotTones)[number];

export interface DotProps {
  /** A state color. Ignored when `hue` is set. */
  tone?: DotTone;
  /** A plain hue. Wins over `tone`. */
  hue?: SymbolHue;
  /** A soft pulse. It is the only motion in the Overview (§9.5). */
  live?: boolean;
  /** Names the dot for assistive technology. Without it the dot is decorative. */
  label?: string;
}

/** A small status circle. */
export function Dot({ tone, hue, live = false, label }: DotProps) {
  // Belt and braces: the stylesheet already lets a hue win, and this keeps the markup honest too.
  if (import.meta.env.DEV && tone && hue) console.warn('Dot: both tone and hue set; hue takes precedence');
  return (
    <span
      className="a-dot"
      data-tone={hue ? undefined : (tone ?? 'neutral')}
      data-hue={hue}
      data-live={live ? '' : undefined}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    />
  );
}

/** `color` lists the tones, then the hues, so one gallery entry covers both props. */
Dot.options = { color: [...dotTones, ...symbolHues], live: ['live', 'still'] } as const;
