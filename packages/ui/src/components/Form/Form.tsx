import type { ReactNode } from 'react';
import { Form as AriaForm, type FormProps as AriaFormProps } from 'react-aria-components';

export type FormProps = Omit<AriaFormProps, 'className' | 'style' | 'children'> & {
  /** Sections, and rows that stand outside one, such as the actions. */
  children: ReactNode;
};

/**
 * A native form that stacks its sections. `validationErrors` maps a field's `name` to the message it shows,
 * which is where a server's errors go. Each message clears when its field changes.
 */
export function Form({ children, ...rest }: FormProps) {
  return (
    <AriaForm {...rest} className="a-form">
      {children}
    </AriaForm>
  );
}

Form.options = {};
