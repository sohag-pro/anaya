import { Children, isValidElement, useId, type ReactNode } from 'react';
import { surfaceRoot } from '../Surface/surface-root';
import { CardHeader, CardTitleContext } from './CardHeader';

export interface CardProps {
  as?: 'section' | 'article' | 'div';
  children: ReactNode;
}

export function Card({ as: Tag = 'section', children }: CardProps) {
  const titleId = useId();
  const hasHeader = Children.toArray(children).some((child) => isValidElement(child) && child.type === CardHeader);
  return (
    <Tag
      {...surfaceRoot('regular', 'a-card')}
      aria-labelledby={hasHeader ? titleId : undefined}
      // A headed section or article is already a region. A div needs the role to be one.
      role={Tag === 'div' && hasHeader ? 'region' : undefined}
    >
      <CardTitleContext.Provider value={titleId}>{children}</CardTitleContext.Provider>
    </Tag>
  );
}

Card.options = {};
