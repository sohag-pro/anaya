import type { ReactNode } from 'react';
import { Row } from '../../layout/Row';

export const formRowOptions = {
  variant: ['field', 'actions'],
} as const;

export type FormRowVariant = (typeof formRowOptions.variant)[number];

export interface FormRowProps {
  variant?: FormRowVariant;
  /** One field or control, or the buttons of an actions row. */
  children: ReactNode;
}

/** A row of a form: one `field`, or the form's `actions` aligned to the inline end. */
export function FormRow({ variant = 'field', children }: FormRowProps) {
  return (
    <div className="a-form-row" data-variant={variant}>
      {variant === 'actions' ? (
        <Row justify="end" wrap controls>
          {children}
        </Row>
      ) : (
        children
      )}
    </div>
  );
}

FormRow.options = formRowOptions;
