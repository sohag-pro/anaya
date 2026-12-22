import type { ReactNode } from 'react';
import { Row } from '../../layout/Row';

export interface ToolbarGroupProps {
  children: ReactNode;
}

/** Controls that stay together. A hairline separates it from the group before it. */
export function ToolbarGroup({ children }: ToolbarGroupProps) {
  return (
    <div className="a-toolbar-group" role="group">
      <Row controls gap="xs">
        {children}
      </Row>
    </div>
  );
}
