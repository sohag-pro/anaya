import type { ReactNode } from 'react';
import { Button as AriaButton, type ButtonProps as AriaButtonProps } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import { surfaceRoot } from '../Surface/surface-root';

export const buttonOptions = {
  variant: ['primary', 'tinted', 'secondary', 'plain', 'glass'],
  size: ['sm', 'md', 'lg'],
  tone: ['accent', 'critical'],
} as const;

export type ButtonVariant = (typeof buttonOptions.variant)[number];
export type ButtonSize = (typeof buttonOptions.size)[number];
export type ButtonTone = (typeof buttonOptions.tone)[number];

/** Rejects the empty string literal at compile time. A caller who widens through `string` is caught in dev below. */
export type NonEmpty<T extends string> = T extends '' ? never : T;

export type ButtonProps<L extends string = string> = Omit<AriaButtonProps, 'className' | 'style' | 'children'> & {
  variant?: ButtonVariant;
  size?: ButtonSize;
  tone?: ButtonTone;
} & (
    | { children: ReactNode; icon?: IconName; label?: undefined }
    | { children?: undefined; icon: IconName; label: L & NonEmpty<L> }
  );

export function Button<L extends string = string>({
  variant = 'secondary',
  size = 'md',
  tone = 'accent',
  icon,
  label,
  children,
  ...rest
}: ButtonProps<L>) {
  if (import.meta.env.DEV && label === '') {
    console.warn('Button: label must not be empty. An icon-only button needs an accessible name.');
  }
  const root = variant === 'glass' ? surfaceRoot('clear', 'a-button') : { className: 'a-button' };
  const iconOnly = label !== undefined;
  return (
    <AriaButton
      {...rest}
      {...root}
      aria-label={label ?? rest['aria-label']}
      data-variant={variant}
      data-size={size}
      data-tone={tone}
      data-icon-only={iconOnly || undefined}
    >
      {icon && <Icon name={icon} />}
      {!iconOnly && <span className="a-button-label">{children}</span>}
    </AriaButton>
  );
}

Button.options = buttonOptions;
