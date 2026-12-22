import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { ShellReactContext, type ShellContext } from '../AppShell/shell-context';
import { Button } from '../Button/Button';
import { Menu, MenuItem } from './Menu';
import { MenuPreviewBox } from './MenuPreviewBox';
import { MenuTrigger } from './MenuTrigger';

const none = () => undefined;

/** An open menu that portals into a box of its own, so it sits in the gallery cell and not over the page. */
function MenuPreview() {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const shell: ShellContext = {
    densityComputed: 'regular',
    overlayModal: null,
    overlayPopover: host,
    scrollRoot: null,
    live: none,
  };
  return (
    <ShellReactContext.Provider value={shell}>
      <MenuPreviewBox boxRef={setHost}>
        {host ? (
          <MenuTrigger defaultOpen>
            <Button id="gallery-menu-trigger">Actions</Button>
            <Menu labelledBy="gallery-menu-trigger">
              <MenuItem id="rename" label="Rename" icon="notes" shortcut="⌘R" onAction={none} />
              <MenuItem id="share" label="Share" icon="arrow-up-right" onAction={none} />
              <MenuItem id="delete" label="Delete" icon="close" destructive onAction={none} />
            </Menu>
          </MenuTrigger>
        ) : null}
      </MenuPreviewBox>
    </ShellReactContext.Provider>
  );
}

export default [
  defineGallery({
    name: 'Menu',
    options: Menu.options,
    render: () => <MenuPreview />,
  }),
];
