import { useId, type ReactNode } from 'react';
import { Text } from '../Text/Text';

export interface SidebarGroupProps {
  /** Without a label the group has no header. */
  label?: string;
  children: ReactNode;
}

export function SidebarGroup({ label, children }: SidebarGroupProps) {
  const labelId = useId();
  return (
    <div className="a-sidebar-group">
      {/* Stand-in until Task 18 adds Separator. The first group hides it in CSS. */}
      {label && <hr className="a-sidebar-separator" />}
      {label && (
        <div className="a-sidebar-group-label" id={labelId}>
          <Text variant="footnote">{label}</Text>
        </div>
      )}
      <ul className="a-sidebar-list" role="list" aria-labelledby={label ? labelId : undefined}>
        {children}
      </ul>
    </div>
  );
}
