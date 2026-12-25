import {
  FieldError,
  Input,
  Label,
  Text as AriaText,
  TextField as AriaTextField,
  type TextFieldProps as AriaTextFieldProps,
} from 'react-aria-components';

export const textFieldOptions = {
  type: ['text', 'email', 'password', 'tel', 'url'],
} as const;

export type TextFieldType = (typeof textFieldOptions.type)[number];

export type TextFieldProps = Omit<AriaTextFieldProps, 'className' | 'style' | 'children' | 'type'> & {
  /** The visible label above the field. */
  label: string;
  /** Help text between the label and the field, where autofill lists and phone keyboards do not cover it. */
  description?: string;
  /** Marks the field invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
  type?: TextFieldType;
  placeholder?: string;
};

/**
 * A labelled one-line field. Without `errorMessage`, the error line shows the browser's own validation
 * message or the message `Form` holds for this `name` in `validationErrors`.
 */
export function TextField({
  label,
  description,
  errorMessage,
  placeholder,
  type = 'text',
  isInvalid,
  validationBehavior,
  spellCheck,
  ...rest
}: TextFieldProps) {
  return (
    <AriaTextField
      {...rest}
      type={type}
      // An email address is an identifier, not prose.
      spellCheck={spellCheck ?? (type === 'email' ? 'false' : undefined)}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // Under native validation React Aria turns an invalid field into a browser error that stops the form
      // from submitting, so a message the caller passes in (usually the server's) validates through ARIA.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-text-field"
    >
      <Label className="a-text-field-label">{label}</Label>
      {description ? (
        <AriaText slot="description" className="a-text-field-description">
          {description}
        </AriaText>
      ) : null}
      <Input className="a-text-field-input" placeholder={placeholder} />
      <FieldError className="a-text-field-error">{errorMessage || undefined}</FieldError>
    </AriaTextField>
  );
}

TextField.options = textFieldOptions;
