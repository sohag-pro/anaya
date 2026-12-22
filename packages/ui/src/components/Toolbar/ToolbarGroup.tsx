import type { ReactNode } from 'react';
import { Group } from 'react-aria-components';
import { Row } from '../../layout/Row';

export interface ToolbarGroupProps {
  children: ReactNode;
}

/** Controls that stay together. A hairline separates it from the group before it. */
export function ToolbarGroup({ children }: ToolbarGroupProps) {
  return (
    <Group className="a-toolbar-group">
      <Row controls gap="sm">
        {children}
      </Row>
    </Group>
  );
}
