import { Input, SearchField as AriaSearchField, type SearchFieldProps as AriaSearchFieldProps } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import { surfaceRoot } from '../Surface/surface-root';

export const searchFieldOptions = {
  variant: ['glass', 'inline'],
} as const;

export type SearchFieldVariant = (typeof searchFieldOptions.variant)[number];

export type SearchFieldProps = Omit<AriaSearchFieldProps, 'className' | 'style' | 'children'> & {
  variant?: SearchFieldVariant;
  placeholder?: string;
};

/** A search capsule for the toolbar (`glass`) or a bordered field in a form (`inline`). Escape clears it. */
export function SearchField({ variant = 'glass', placeholder, ...rest }: SearchFieldProps) {
  return (
    <AriaSearchField
      {...rest}
      {...surfaceRoot(variant === 'glass' ? 'clear' : 'inset', 'a-search-field')}
      data-variant={variant}
    >
      <Icon name="search" />
      <Input className="a-search-field-input" placeholder={placeholder} />
    </AriaSearchField>
  );
}

SearchField.options = searchFieldOptions;
