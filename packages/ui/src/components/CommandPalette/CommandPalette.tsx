import { useState } from 'react';
import {
  Autocomplete,
  Collection,
  Dialog,
  Header,
  Input,
  Menu,
  MenuItem,
  MenuSection,
  Modal,
  ModalOverlay,
  SearchField,
  useFilter,
} from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import { useShellOptional } from '../AppShell/shell-context';
import { surfaceRoot } from '../Surface/surface-root';
import { Symbol, type SymbolHue } from '../Symbol/Symbol';

export interface CommandItem {
  id: string;
  label: string;
  icon?: IconName;
  /** When set, the icon renders as a small Symbol in that hue. */
  hue?: SymbolHue;
  /** Secondary text, also searched. */
  detail?: string;
  /** Searched, not shown. */
  keywords?: string[];
  /** Shown at the end of the row as text, e.g. "⌘K". It does not bind a key. */
  shortcut?: string;
}

export interface CommandGroup {
  id: string;
  label: string;
  items: CommandItem[];
}

export interface CommandPaletteProps {
  isOpen: boolean;
  onOpenChange(isOpen: boolean): void;
  groups: CommandGroup[];
  /** Called on Enter or a click on an item; the palette then closes. */
  onAction(id: string): void;
  placeholder?: string;
  /** The accessible name of the dialog and its search field. */
  label?: string;
  /** Lets the app add server results as groups while typing. */
  onInputChange?(text: string): void;
  emptyText?: string;
}

type Contains = (text: string, query: string) => boolean;

function matches(item: CommandItem, query: string, contains: Contains): boolean {
  return [item.label, item.detail ?? '', ...(item.keywords ?? [])].some((text) => contains(text, query));
}

/**
 * Filters the groups for a query. A group that was there with an empty query is the palette's own and is
 * filtered; a group that appeared while typing came from `onInputChange` and is shown as given. Empty groups are
 * dropped.
 */
export function filterCommandGroups(groups: CommandGroup[], query: string, ownGroupIds: ReadonlySet<string>, contains: Contains): CommandGroup[] {
  const trimmed = query.trim();
  return groups
    .map((group) =>
      trimmed === '' || !ownGroupIds.has(group.id)
        ? group
        : { ...group, items: group.items.filter((item) => matches(item, trimmed, contains)) },
    )
    .filter((group) => group.items.length > 0);
}

/**
 * ⌘K: search, jump to a section, run an action. A thick glass dialog near the top of the screen, full width on
 * compact. React Aria gives the field virtual focus over the list: arrow keys move, Enter runs, Escape clears the
 * text and then closes. It portals into the shell's popover host (`--z-overlay`), or the body outside a shell.
 */
export function CommandPalette({
  isOpen,
  onOpenChange,
  groups,
  onAction,
  placeholder = 'Search or jump to…',
  label = 'Command palette',
  onInputChange,
  emptyText = 'No matches',
}: CommandPaletteProps) {
  const shell = useShellOptional();
  const [query, setQuery] = useState('');
  const { contains } = useFilter({ sensitivity: 'base' });
  // The groups present with an empty query are the palette's own; later ones are results from the app.
  const groupIds = groups.map((group) => group.id).join('\n');
  const [ownGroupIds, setOwnGroupIds] = useState(groupIds);
  if (query === '' && ownGroupIds !== groupIds) setOwnGroupIds(groupIds);

  const changeQuery = (text: string) => {
    setQuery(text);
    onInputChange?.(text);
  };
  const changeOpen = (open: boolean) => {
    if (!open && query !== '') changeQuery('');
    onOpenChange(open);
  };

  const visible = filterCommandGroups(groups, query, new Set(ownGroupIds.split('\n')), contains);

  return (
    <ModalOverlay
      className="a-command-palette-scrim"
      isOpen={isOpen}
      onOpenChange={changeOpen}
      isDismissable
      UNSTABLE_portalContainer={shell?.overlayPopover ?? undefined}
    >
      <Modal {...surfaceRoot('thick', 'a-command-palette')}>
        <Dialog className="a-command-palette-dialog" aria-label={label}>
          <Autocomplete inputValue={query} onInputChange={changeQuery}>
            <SearchField className="a-command-palette-field" aria-label={label} autoFocus>
              <Icon name="search" />
              <Input className="a-command-palette-input" placeholder={placeholder} />
            </SearchField>
            <Menu
              className="a-command-palette-list"
              aria-label={label}
              items={visible}
              onAction={(key) => {
                onAction(String(key));
                changeOpen(false);
              }}
              renderEmptyState={() => <div className="a-command-palette-empty">{emptyText}</div>}
            >
              {(group) => (
                <MenuSection id={group.id} className="a-command-palette-section">
                  <Header className="a-command-palette-header">{group.label}</Header>
                  <Collection items={group.items}>
                    {(item) => (
                      <MenuItem id={item.id} textValue={item.label} className="a-command-palette-item">
                        {item.icon && item.hue ? <Symbol icon={item.icon} hue={item.hue} size="sm" /> : null}
                        {item.icon && !item.hue ? <Icon name={item.icon} /> : null}
                        <span className="a-command-palette-item-text">
                          <span className="a-command-palette-item-label">{item.label}</span>
                          {item.detail ? <span className="a-command-palette-item-detail">{item.detail}</span> : null}
                        </span>
                        {item.shortcut ? <kbd className="a-command-palette-item-shortcut">{item.shortcut}</kbd> : null}
                      </MenuItem>
                    )}
                  </Collection>
                </MenuSection>
              )}
            </Menu>
          </Autocomplete>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

CommandPalette.options = {};
