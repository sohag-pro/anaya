import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';

export const symbolHues = ['blue', 'green', 'orange', 'red', 'purple', 'teal', 'indigo', 'yellow', 'pink', 'mint', 'gray'] as const;
export type SymbolHue = (typeof symbolHues)[number];
export const symbolShapes = ['squircle', 'circle'] as const;
export type SymbolShape = (typeof symbolShapes)[number];
export const symbolSizes = ['sm', 'md', 'lg', 'xl'] as const;
export type SymbolSize = (typeof symbolSizes)[number];

export interface SymbolProps {
  icon: IconName;
  hue: SymbolHue;
  size?: SymbolSize;
  shape?: SymbolShape;
  /** Names the symbol for assistive technology. Without it the symbol is decorative. */
  label?: string;
}

/** A white glyph on a hue gradient. The module's own name usually sits beside it, so it is decorative by default. */
export function Symbol({ icon, hue, size = 'md', shape = 'squircle', label }: SymbolProps) {
  return (
    <span
      className="a-symbol"
      data-hue={hue}
      data-size={size}
      data-shape={shape}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      <Icon name={icon} />
    </span>
  );
}

Symbol.options = { hue: symbolHues, size: symbolSizes, shape: symbolShapes };
