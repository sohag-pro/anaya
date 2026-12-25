import type { ReactNode } from 'react';
import { FieldError, SwitchButton, SwitchField, Text as AriaText, type SwitchFieldProps } from 'react-aria-components';

export type SwitchProps = Omit<SwitchFieldProps, 'className' | 'style' | 'children'> & {
  /** The visible label, at the start of the row. */
  children: ReactNode;
  /** Help text under the label. */
  description?: string;
  /** Marks the switch invalid and shows this under the label. It never blocks the next submit. */
  errorMessage?: string;
};

/**
 * An on or off setting that applies at once, in the style of System Settings: the label at the start, the
 * switch at the inline end. A click anywhere on the label toggles it.
 */
export function Switch({ children, description, errorMessage, isInvalid, validationBehavior, ...rest }: SwitchProps) {
  return (
    <SwitchField
      {...rest}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // As in TextField: a message from the caller must not become a browser error that stops the submit.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-switch"
    >
      <SwitchButton className="a-switch-button">
        <span className="a-switch-label">{children}</span>
        <span className="a-switch-track" aria-hidden="true">
          <span className="a-switch-thumb" />
        </span>
      </SwitchButton>
      {description ? (
        <AriaText slot="description" className="a-switch-description">
          {description}
        </AriaText>
      ) : null}
      <FieldError className="a-switch-error">{errorMessage || undefined}</FieldError>
    </SwitchField>
  );
}

Switch.options = {};
