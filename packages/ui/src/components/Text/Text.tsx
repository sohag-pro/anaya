import type { ReactNode } from 'react';
import { tones } from '../../tones';

export const textVariants = [
  'large-title',
  'title-1',
  'title-2',
  'title-3',
  'headline',
  'body',
  'callout',
  'subheadline',
  'footnote',
  'caption',
  'caption-2',
] as const;
export type TextVariant = (typeof textVariants)[number];

export const textColors = ['primary', 'secondary', 'tertiary', 'link', ...tones] as const;
export type TextColor = (typeof textColors)[number];

export interface TextProps {
  variant?: TextVariant;
  /** Without a color, the text inherits its color. */
  color?: TextColor;
  /** Tabular figures, for numbers in data, times and counts. */
  numeric?: boolean;
  /** Keeps the text on one line and ends it with an ellipsis. */
  truncate?: boolean;
  as?: 'span' | 'p' | 'div' | 'h1' | 'h2' | 'h3' | 'h4' | 'label' | 'time';
  id?: string;
  children: ReactNode;
}

export function Text({ variant = 'body', color, numeric, truncate, as: Tag = 'span', id, children }: TextProps) {
  return (
    <Tag
      className="a-text"
      id={id}
      data-variant={variant}
      data-color={color}
      data-numeric={numeric ? '' : undefined}
      data-truncate={truncate ? '' : undefined}
    >
      {children}
    </Tag>
  );
}

Text.options = { variant: textVariants, color: textColors };
