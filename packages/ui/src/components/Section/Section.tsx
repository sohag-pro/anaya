import type { ReactNode } from 'react';
import { Link } from '../Link/Link';
import { Text } from '../Text/Text';

export interface SectionProps {
  title: string;
  /** Shown beside the title. Zero is a real count and shows. */
  count?: number;
  /** A standalone link pinned to the inline end of the header. */
  link?: { href: string; label: string };
  children: ReactNode;
}

/** A titled group of content. The title is an `h2`, so a page's `PageHeader` stays the only `h1`. */
export function Section({ title, count, link, children }: SectionProps) {
  return (
    <section className="a-section">
      <div className="a-section-header">
        <h2 className="a-section-title">{title}</h2>
        {count !== undefined ? (
          <span className="a-section-count">
            <Text variant="subheadline">{count}</Text>
          </span>
        ) : null}
        {link ? (
          <span className="a-section-link">
            <Link variant="standalone" href={link.href}>{link.label}</Link>
          </span>
        ) : null}
      </div>
      {children}
    </section>
  );
}

Section.options = {};
