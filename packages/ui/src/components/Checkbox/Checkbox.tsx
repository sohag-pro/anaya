import type { ReactNode } from 'react';
import { CheckboxButton, CheckboxField, FieldError, type CheckboxFieldProps } from 'react-aria-components';
import { Icon } from '../../icons/Icon';

export type CheckboxProps = Omit<CheckboxFieldProps, 'className' | 'style' | 'children'> & {
  /** The visible label beside the box. */
  children: ReactNode;
  /** Marks the box invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
};

/** A labelled box for one yes or no choice. A click anywhere on the label toggles it. */
export function Checkbox({ children, errorMessage, isInvalid, validationBehavior, ...rest }: CheckboxProps) {
  return (
    <CheckboxField
      {...rest}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // As in TextField: a message from the caller must not become a browser error that stops the submit.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-checkbox"
    >
      <CheckboxButton className="a-checkbox-button">
        {({ isSelected, isIndeterminate }) => (
          <>
            <span className="a-checkbox-box" aria-hidden="true">
              {isIndeterminate ? <Icon name="minus" /> : isSelected ? <Icon name="check" /> : null}
            </span>
            <span className="a-checkbox-label">{children}</span>
          </>
        )}
      </CheckboxButton>
      <FieldError className="a-checkbox-error">{errorMessage || undefined}</FieldError>
    </CheckboxField>
  );
}

Checkbox.options = {};
