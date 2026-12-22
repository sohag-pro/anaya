import type { ReactNode } from 'react';

export interface PageHeaderProps {
  /** The page's name. */
  title: string;
  subtitle?: ReactNode;
  /** Controls pinned to the inline end, usually a `Row` with `controls`. */
  actions?: ReactNode;
}

/**
 * The large-title heading of a page. The title is the page's `h1`, so render one PageHeader per page. The title
 * wraps freely, even a long unbroken string, and the actions keep their natural size at the inline end.
 */
export function PageHeader({ title, subtitle, actions }: PageHeaderProps) {
  return (
    <header className="a-page-header">
      <div className="a-page-header-text">
        <h1 className="a-page-header-title">{title}</h1>
        {subtitle ? <p className="a-page-header-subtitle">{subtitle}</p> : null}
      </div>
      {actions ? <div className="a-page-header-actions">{actions}</div> : null}
    </header>
  );
}

PageHeader.options = {};
