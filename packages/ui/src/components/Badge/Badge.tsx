import type { ReactNode } from 'react';

export const badgeTones = ['neutral', 'critical'] as const;
export type BadgeTone = (typeof badgeTones)[number];

export interface BadgeProps {
  tone?: BadgeTone;
  /** The count. */
  children: ReactNode;
  /** What the count counts, such as "unread". Screen readers announce "5 unread". */
  label?: string;
  /** Lets a parent point `aria-describedby` at the badge. */
  id?: string;
}

/** A small capsule with a count. The visible count is hidden from screen readers, which get a text equivalent instead. */
export function Badge({ tone = 'neutral', children, label, id }: BadgeProps) {
  return (
    <span className="a-badge" data-tone={tone} id={id}>
      <span aria-hidden="true">{children}</span>
      <span className="a-badge-text">
        {children}
        {label ? ` ${label}` : ''}
      </span>
    </span>
  );
}

Badge.options = { tone: badgeTones } as const;
