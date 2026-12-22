import type { ReactNode } from 'react';
import { Link as AriaLink, type LinkProps as AriaLinkProps } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';

export const linkOptions = {
  variant: ['inline', 'standalone'],
} as const;

export type LinkVariant = (typeof linkOptions.variant)[number];

export type LinkProps = Omit<AriaLinkProps, 'className' | 'style' | 'children'> & {
  variant?: LinkVariant;
  /** Shown before the label on the standalone variant only. */
  icon?: IconName;
  children: ReactNode;
};

export function Link({ variant = 'inline', icon, children, ...rest }: LinkProps) {
  const standalone = variant === 'standalone';
  return (
    <AriaLink {...rest} className="a-link" data-variant={variant}>
      {standalone && icon && <Icon name={icon} />}
      <span className="a-link-label">{children}</span>
      {standalone && <Icon name="chevron-right" />}
    </AriaLink>
  );
}

Link.options = linkOptions;
