import {
  FieldError,
  Label,
  Text as AriaText,
  TextArea as AriaTextArea,
  TextField as AriaTextField,
  type TextFieldProps as AriaTextFieldProps,
} from 'react-aria-components';

export type TextAreaProps = Omit<AriaTextFieldProps, 'className' | 'style' | 'children' | 'type' | 'inputMode'> & {
  /** The visible label above the field. */
  label: string;
  /** Help text between the label and the field. */
  description?: string;
  /** Marks the field invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
  placeholder?: string;
  /** Visible lines of text before the field scrolls. The person can drag it taller. */
  rows?: number;
};

/**
 * A labelled multi-line field, for notes and messages. Without `errorMessage`, the error line shows the browser's
 * own validation message or the message `Form` holds for this `name` in `validationErrors`.
 */
export function TextArea({ label, description, errorMessage, placeholder, rows = 4, isInvalid, validationBehavior, ...rest }: TextAreaProps) {
  return (
    <AriaTextField
      {...rest}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // As in TextField: a message from the caller must not become a browser error that stops the submit.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-text-area"
    >
      <Label className="a-text-area-label">{label}</Label>
      {description ? (
        <AriaText slot="description" className="a-text-area-description">
          {description}
        </AriaText>
      ) : null}
      <AriaTextArea className="a-text-area-input" placeholder={placeholder} rows={rows} />
      <FieldError className="a-text-area-error">{errorMessage || undefined}</FieldError>
    </AriaTextField>
  );
}

TextArea.options = {};
