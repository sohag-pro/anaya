import { createContext, useContext, useId, type ReactNode } from 'react';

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
  const ownId = useId();
  // Outside a Card the header names itself, so a nested header never repeats an id.
  const id = useContext(CardTitleContext) ?? ownId;
  return (
    <div className="a-card-header">
      <div className="a-card-header-text">
        <Heading className="a-card-header-title" id={id}>
          {title}
        </Heading>
        {subtitle != null && subtitle !== '' && subtitle !== false && subtitle !== 0 && (
          <p className="a-card-header-subtitle">{subtitle}</p>
        )}
      </div>
      {actions && <div className="a-card-header-actions">{actions}</div>}
    </div>
  );
}
