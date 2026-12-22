import type { ReactNode } from 'react';

/** Gallery only: a box that holds an open menu in place of the page. */
export function MenuPreviewBox({ boxRef, children }: { boxRef: (el: HTMLDivElement | null) => void; children: ReactNode }) {
  return (
    <div ref={boxRef} className="a-menu-preview">
      {children}
    </div>
  );
}
