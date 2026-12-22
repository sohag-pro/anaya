import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { ShellReactContext, type ShellContext, type ShellDensity } from '../AppShell/shell-context';
import { Button } from '../Button/Button';
import { Text } from '../Text/Text';
import { Sheet, type SheetSize } from './Sheet';
import { SheetPreviewBox } from './SheetPreviewBox';

const none = () => undefined;

/**
 * An open sheet that portals into a box of its own, so it sits in the gallery cell and not over the page.
 * The box is the containing block of the fixed scrim (see `.a-sheet-preview`).
 */
function SheetPreview({ size, density }: { size: SheetSize; density: ShellDensity }) {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const [isOpen, setOpen] = useState(true);
  const shell: ShellContext = {
    densityComputed: density,
    overlayModal: host,
    overlayPopover: null,
    scrollRoot: null,
    live: none,
  };
  return (
    <>
      <Button variant="glass" onPress={() => setOpen(true)}>Open sheet</Button>
      <SheetPreviewBox boxRef={setHost} />
      <ShellReactContext.Provider value={shell}>
        {host ? (
          <Sheet
            isOpen={isOpen}
            onOpenChange={setOpen}
            size={size}
            title="Plan"
            footer={<Button variant="primary" onPress={() => setOpen(false)}>Done</Button>}
          >
            <Text>Pick a plan for this month.</Text>
          </Sheet>
        ) : null}
      </ShellReactContext.Provider>
    </>
  );
}

export default [
  defineGallery({
    name: 'Sheet',
    options: Sheet.options,
    render: ({ size }) => <SheetPreview size={size} density="regular" />,
    extras: [{ label: 'Sheet, compact', render: () => <SheetPreview size="md" density="compact" /> }],
  }),
];
