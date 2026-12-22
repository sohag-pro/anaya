import type { ReactNode } from 'react';
import { Toolbar as AriaToolbar } from 'react-aria-components';
import { Row } from '../../layout/Row';
import { surfaceRoot } from '../Surface/surface-root';

export interface ToolbarProps {
  /** Controls and `ToolbarGroup`s, in reading order. */
  children: ReactNode;
}

/** The floating capsule of page-level controls. In the shell it sits in the toolbar area. */
export function Toolbar({ children }: ToolbarProps) {
  return (
    <AriaToolbar {...surfaceRoot('clear', 'a-toolbar')}>
      <Row controls gap="sm">
        {children}
      </Row>
    </AriaToolbar>
  );
}

Toolbar.options = {};
