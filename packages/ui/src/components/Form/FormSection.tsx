import { Children, Fragment, isValidElement, useId, type ReactNode } from 'react';
import { Separator } from '../Separator/Separator';
import { surfaceRoot } from '../Surface/surface-root';

export interface FormSectionProps {
  /** An `h2` above the group, which also names it. */
  title?: string;
  /** Help text under the group. */
  footer?: ReactNode;
  /** One `FormRow` each. A separator goes between them. */
  children: ReactNode;
}

/** A grouped, inset set of rows, in the style of System Settings. */
export function FormSection({ title, footer, children }: FormSectionProps) {
  const titleId = useId();
  const footerId = useId();
  return (
    <div
      className="a-form-section"
      role={title || footer ? 'group' : undefined}
      aria-labelledby={title ? titleId : undefined}
      aria-describedby={footer ? footerId : undefined}
    >
      {title ? (
        <h2 className="a-form-section-title" id={titleId}>
          {title}
        </h2>
      ) : null}
      <div {...surfaceRoot('inset', 'a-form-section-body')}>
        {Children.toArray(children).map((row, index) => (
          <Fragment key={isValidElement(row) ? row.key : index}>
            {index > 0 ? <Separator inset="inline" /> : null}
            {row}
          </Fragment>
        ))}
      </div>
      {footer ? (
        <p className="a-form-section-footer" id={footerId}>
          {footer}
        </p>
      ) : null}
    </div>
  );
}
