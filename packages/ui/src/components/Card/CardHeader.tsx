import { createContext, type ReactNode } from 'react';

/** The id Card provides so the header's title can name the card's region. */
export const CardTitleContext = createContext<string | undefined>(undefined);

export interface CardHeaderProps {
  title: ReactNode;
  subtitle?: ReactNode;
  actions?: ReactNode;
  level?: 2 | 3 | 4;
}

export function CardHeader({ title, subtitle, actions, level = 2 }: CardHeaderProps) {
  const Heading = `h${level}` as const;
  return (
    <CardTitleContext.Consumer>
      {(id) => (
        <div className="a-card-header">
          <div className="a-card-header-text">
            <Heading className="a-card-header-title" id={id}>
              {title}
            </Heading>
            {subtitle && <p className="a-card-header-subtitle">{subtitle}</p>}
          </div>
          {actions && <div className="a-card-header-actions">{actions}</div>}
        </div>
      )}
    </CardTitleContext.Consumer>
  );
}
