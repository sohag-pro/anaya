import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { ShellReactContext, type ShellContext } from '../AppShell/shell-context';
import { Button } from '../Button/Button';
import { CommandPalette, type CommandGroup } from './CommandPalette';
import { CommandPalettePreviewBox } from './CommandPalettePreviewBox';

const none = () => undefined;

const groups: CommandGroup[] = [
  {
    id: 'go',
    label: 'Go to',
    items: [
      { id: 'go-overview', label: 'Overview', icon: 'overview', hue: 'blue', keywords: ['home', 'dashboard'] },
      { id: 'go-tasks', label: 'Tasks', icon: 'tasks', hue: 'orange', detail: '3 due today', keywords: ['todo'] },
      { id: 'go-money', label: 'Money', icon: 'money', hue: 'green', detail: 'Budget and spending', keywords: ['budget'] },
    ],
  },
  {
    id: 'create',
    label: 'Create',
    items: [
      { id: 'new-task', label: 'New task', icon: 'plus', keywords: ['add', 'todo'] },
      { id: 'new-note', label: 'New note', icon: 'notes', keywords: ['add', 'write'] },
    ],
  },
  {
    id: 'settings',
    label: 'Settings',
    items: [{ id: 'open-settings', label: 'Settings', icon: 'settings', detail: 'Appearance, accounts and modules', shortcut: '⌘,' }],
  },
];

/**
 * An open palette that portals into a box of its own, so it sits in the gallery cell and not over the page.
 * The box is the containing block of the fixed scrim (see `.a-command-palette-preview`).
 */
function CommandPalettePreview() {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const [isOpen, setOpen] = useState(true);
  const shell: ShellContext = {
    densityComputed: 'regular',
    overlayModal: null,
    overlayPopover: host,
    scrollRoot: null,
    live: none,
  };
  return (
    <>
      <Button variant="glass" onPress={() => setOpen(true)}>
        Open palette
      </Button>
      <CommandPalettePreviewBox boxRef={setHost} />
      <ShellReactContext.Provider value={shell}>
        {host ? <CommandPalette isOpen={isOpen} onOpenChange={setOpen} groups={groups} onAction={none} /> : null}
      </ShellReactContext.Provider>
    </>
  );
}

export default [
  defineGallery({
    name: 'CommandPalette',
    options: CommandPalette.options,
    render: () => <CommandPalettePreview />,
  }),
];
