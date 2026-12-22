import type { ReactNode } from 'react';
import { Row } from '../../layout/Row';
import { surfaceRoot } from '../Surface/surface-root';

export interface ToolbarProps {
  /** Controls and `ToolbarGroup`s, in reading order. */
  children: ReactNode;
}

/** The floating capsule of page-level controls. In the shell it sits in the toolbar area. */
export function Toolbar({ children }: ToolbarProps) {
  return (
    <div role="toolbar" {...surfaceRoot('clear', 'a-toolbar')}>
      <Row controls gap="xs">
        {children}
      </Row>
    </div>
  );
}

Toolbar.options = {};
