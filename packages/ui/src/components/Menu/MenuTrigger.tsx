import type { ReactNode } from 'react';
import { MenuTrigger as AriaMenuTrigger } from 'react-aria-components';

export interface MenuTriggerProps {
  /** A `Button` followed by a `Menu`. */
  children: ReactNode;
  isOpen?: boolean;
  defaultOpen?: boolean;
  onOpenChange?(open: boolean): void;
}

/** Connects a `Button` to the `Menu` beside it: press, Enter, Space or ArrowDown opens it. */
export function MenuTrigger(props: MenuTriggerProps) {
  return <AriaMenuTrigger {...props} />;
}
