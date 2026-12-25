import type { ReactNode } from 'react';
import { Button as AriaButton } from 'react-aria-components';
import { Text } from '../Text/Text';

export interface ListRowProps {
  /** Usually a `Symbol` or a `CheckCircle`. */
  leading?: ReactNode;
  title: ReactNode;
  subtitle?: ReactNode;
  /** Usually a value, a `Badge` or a chevron icon. */
  trailing?: ReactNode;
  /** Makes the whole row a button. Leave it out when `leading` or `trailing` holds a control: buttons can't nest. */
  onPress?(): void;
}

export function ListRow({ leading, title, subtitle, trailing, onPress }: ListRowProps) {
  const content = (
    <>
      {leading ? <span className="a-list-row-leading">{leading}</span> : null}
      <span className="a-list-row-text">
        <Text>{title}</Text>
        {subtitle ? (
          <span className="a-list-row-subtitle">
            <Text variant="subheadline">{subtitle}</Text>
          </span>
        ) : null}
      </span>
      {trailing ? <span className="a-list-row-trailing">{trailing}</span> : null}
    </>
  );
  return (
    <li className="a-list-item">
      {onPress ? (
        <AriaButton className="a-list-row" data-interactive="" onPress={onPress}>
          {content}
        </AriaButton>
      ) : (
        <div className="a-list-row">{content}</div>
      )}
    </li>
  );
}
