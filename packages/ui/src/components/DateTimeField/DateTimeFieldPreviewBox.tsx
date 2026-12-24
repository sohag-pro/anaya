import type { ReactNode } from 'react';

/** Gallery only: a box that holds an open calendar in place of the page. */
export function DateTimeFieldPreviewBox({ boxRef, children }: { boxRef: (el: HTMLDivElement | null) => void; children: ReactNode }) {
  return (
    <div ref={boxRef} className="a-date-time-field-preview">
      {children}
    </div>
  );
}
