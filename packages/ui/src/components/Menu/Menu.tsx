import { createContext, useContext, useState, type ReactNode } from 'react';
import { Menu as AriaMenu, MenuItem as AriaMenuItem, Popover } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import { useShellOptional } from '../AppShell/shell-context';
import { SheetPopoverContext } from '../Sheet/Sheet';
import { surfaceRoot } from '../Surface/surface-root';

export interface MenuProps {
  children: ReactNode;
  /** The id of the element that names the menu, usually the trigger. Needed when the trigger has no visible text. */
  labelledBy?: string;
}

export interface MenuItemProps {
  id: string;
  label: string;
  icon?: IconName;
  /** Shown at the end of the row as text. It does not bind a key. */
  shortcut?: string;
  /** Asks for a second activation before `onAction` runs. */
  destructive?: boolean;
  onAction(): void;
}

interface ConfirmState {
  pendingId: string | null;
  setPendingId(id: string | null): void;
}

const ConfirmContext = createContext<ConfirmState>({ pendingId: null, setPendingId: () => undefined });

/**
 * The popup of a `MenuTrigger`: a thick glass popover holding a keyboard-navigable list. React Aria gives it arrow
 * keys with wrap, typeahead, Escape to close and focus return. It portals into the sheet's popover host when it
 * opens inside a sheet, else into the shell's popover host, else the body.
 */
export function Menu({ children, labelledBy }: MenuProps) {
  const sheetHost = useContext(SheetPopoverContext);
  const shellHost = useShellOptional()?.overlayPopover;
  const portal = sheetHost ?? shellHost ?? undefined;
  return (
    <Popover {...surfaceRoot('thick', 'a-menu')} UNSTABLE_portalContainer={portal} placement="bottom start" offset={6}>
      <MenuBody labelledBy={labelledBy}>{children}</MenuBody>
    </Popover>
  );
}

/** Holds the pending confirm. It mounts with the popover, so a closed menu always reopens with nothing pending. */
function MenuBody({ children, labelledBy }: MenuProps) {
  const [pendingId, setPendingId] = useState<string | null>(null);
  return (
    <ConfirmContext.Provider value={{ pendingId, setPendingId }}>
      {/* No box of its own: it only lets Escape be caught before the popover sees it. */}
      <div
        className="a-menu-keys"
        onKeyDownCapture={(event) => {
          // Escape on a pending confirm backs out of the confirm and leaves the menu open.
          if (pendingId !== null && event.key === 'Escape') {
            event.stopPropagation();
            setPendingId(null);
          }
        }}
      >
        <AriaMenu className="a-menu-list" aria-labelledby={labelledBy}>
          {children}
        </AriaMenu>
      </div>
    </ConfirmContext.Provider>
  );
}

export function MenuItem({ id, label, icon, shortcut, destructive, onAction }: MenuItemProps) {
  const { pendingId, setPendingId } = useContext(ConfirmContext);
  const pending = destructive === true && pendingId === id;
  return (
    <AriaMenuItem
      id={id}
      textValue={label}
      className="a-menu-item"
      data-destructive={destructive || undefined}
      data-pending-confirm={pending || undefined}
      shouldCloseOnSelect={!destructive || pending}
      onAction={() => {
        if (destructive && !pending) {
          setPendingId(id);
          return;
        }
        setPendingId(null);
        onAction();
      }}
      onBlur={() => {
        if (pending) setPendingId(null);
      }}
    >
      {icon ? <Icon name={icon} /> : null}
      <span className="a-menu-item-label">{pending ? 'Press again to confirm' : label}</span>
      <span className="a-menu-item-announce" aria-live="polite" aria-atomic="true">
        {pending ? 'Press again to confirm' : ''}
      </span>
      {shortcut && !pending ? <kbd className="a-menu-item-shortcut">{shortcut}</kbd> : null}
    </AriaMenuItem>
  );
}

Menu.options = {};
