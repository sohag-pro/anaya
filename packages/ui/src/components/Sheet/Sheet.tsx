import { createContext, useState, type ReactNode } from 'react';
import { Dialog, Heading, Modal, ModalOverlay } from 'react-aria-components';
import { useShellOptional } from '../AppShell/shell-context';

export const sheetSizes = ['sm', 'md', 'lg'] as const;
export type SheetSize = (typeof sheetSizes)[number];

export const sheetOptions = { size: sheetSizes } as const;

export interface SheetProps {
  isOpen: boolean;
  onOpenChange(open: boolean): void;
  /** The width on regular. A compact sheet always spans the screen. */
  size?: SheetSize;
  /** The dialog's name, shown as its `h2`. */
  title: string;
  children: ReactNode;
  /** Pinned below the body, which is the only part that scrolls. */
  footer?: ReactNode;
}

/**
 * The element a popup opened from inside a sheet (a Menu) should portal into. A popup in the shell's popover
 * host (z 200) would sit under the sheet (modal host, z 300), so the sheet provides its own host at the end of
 * the dialog. Null outside a sheet, or until the host has mounted: fall back to `ShellContext.overlayPopover`.
 */
export const SheetPopoverContext = createContext<HTMLElement | null>(null);

/**
 * A modal dialog. On regular it is centred over a blurred scrim; on compact it is pinned to the bottom with
 * rounded top corners. It portals into the shell's modal host, or the body outside a shell. React Aria traps
 * focus, restores it to the opener on close, and closes on Escape or a click on the scrim. A click on the
 * sheet itself, the drag handle included, never dismisses. The handle is decorative; dragging is not built yet.
 */
export function Sheet({ isOpen, onOpenChange, size = 'md', title, children, footer }: SheetProps) {
  const shell = useShellOptional();
  const density = shell?.densityComputed === 'compact' ? 'compact' : 'regular';
  const [popoverHost, setPopoverHost] = useState<HTMLElement | null>(null);
  return (
    <ModalOverlay
      className="a-sheet-scrim"
      data-density={density}
      data-size={size}
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      isDismissable
      UNSTABLE_portalContainer={shell?.overlayModal ?? undefined}
    >
      <Modal className="a-surface a-sheet" data-material="thick">
        <Dialog className="a-sheet-dialog">
          <SheetPopoverContext.Provider value={popoverHost}>
            {density === 'compact' ? <div className="a-sheet-drag-handle" aria-hidden="true" /> : null}
            <header className="a-sheet-header">
              <Heading slot="title" className="a-sheet-title">
                {title}
              </Heading>
            </header>
            <div className="a-sheet-body">{children}</div>
            {footer ? <footer className="a-sheet-footer">{footer}</footer> : null}
            <div ref={setPopoverHost} className="a-sheet-popover-host" data-anaya-sheet-popover-host="" />
          </SheetPopoverContext.Provider>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

Sheet.options = sheetOptions;
