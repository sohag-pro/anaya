import {
  Button as AriaButton,
  FieldError,
  Group,
  Input,
  Label,
  NumberField as AriaNumberField,
  Text as AriaText,
  type NumberFieldProps as AriaNumberFieldProps,
} from 'react-aria-components';
import { Icon } from '../../icons/Icon';

export type NumberFieldProps = Omit<AriaNumberFieldProps, 'className' | 'style' | 'children'> & {
  /** The visible label above the field. */
  label: string;
  /** Help text between the label and the field. */
  description?: string;
  /** Marks the field invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
};

/**
 * A labelled number field with minus and plus buttons. The arrow keys step it, and Page Up, Page Down, Home and
 * End move it further. `formatOptions` shows units, for example `{ style: 'unit', unit: 'minute' }`.
 */
export function NumberField({ label, description, errorMessage, isInvalid, validationBehavior, ...rest }: NumberFieldProps) {
  return (
    <AriaNumberField
      {...rest}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // As in TextField: a message from the caller must not become a browser error that stops the submit.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-number-field"
    >
      <Label className="a-number-field-label">{label}</Label>
      {description ? (
        <AriaText slot="description" className="a-number-field-description">
          {description}
        </AriaText>
      ) : null}
      <Group className="a-number-field-group">
        <Input className="a-number-field-input" />
        <AriaButton slot="decrement" className="a-number-field-step">
          <Icon name="minus" />
        </AriaButton>
        <AriaButton slot="increment" className="a-number-field-step">
          <Icon name="plus" />
        </AriaButton>
      </Group>
      <FieldError className="a-number-field-error">{errorMessage || undefined}</FieldError>
    </AriaNumberField>
  );
}

NumberField.options = {};
