import type { IconName } from './names';
import spriteUrl from './sprite.svg?url';

export const iconSizes = ['xs', 'sm', 'md', 'lg', 'xl'] as const;
export type IconSize = (typeof iconSizes)[number];

export interface IconProps {
  name: IconName;
  /** Without a size, the icon takes `--icon-context-size`. */
  size?: IconSize;
  /** Makes the icon an image with this name. Without it, the icon is decorative. */
  label?: string;
}

export function Icon({ name, size, label }: IconProps) {
  return (
    <svg
      className="a-icon"
      data-size={size}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      focusable="false"
    >
      <use href={`${spriteUrl}#${name}`} />
    </svg>
  );
}

Icon.options = { size: iconSizes };
