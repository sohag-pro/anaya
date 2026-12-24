import { useContext } from 'react';
import {
  Button as AriaButton,
  FieldError,
  Label,
  ListBox,
  ListBoxItem,
  Popover,
  Select as AriaSelect,
  SelectValue,
  Text as AriaText,
} from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import { useShellOptional } from '../AppShell/shell-context';
import { SheetPopoverContext } from '../Sheet/Sheet';
import { surfaceRoot } from '../Surface/surface-root';

export interface SelectItem {
  id: string;
  label: string;
  /** A second line under the label, in the list only. */
  description?: string;
}

export interface SelectProps {
  /** The visible label above the field. */
  label: string;
  items: readonly SelectItem[];
  /** The selected item's id (controlled). `null` selects nothing. */
  selectedKey?: string | null;
  /** The item selected at first (uncontrolled). */
  defaultSelectedKey?: string;
  onSelectionChange?(key: string | null): void;
  /** Shown while nothing is selected. */
  placeholder?: string;
  /** Submits the selected id under this name, and picks up `Form` validationErrors for it. */
  name?: string;
  /** Help text between the label and the field. */
  description?: string;
  /** Marks the field invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
  isRequired?: boolean;
  isDisabled?: boolean;
  isOpen?: boolean;
  defaultOpen?: boolean;
  onOpenChange?(open: boolean): void;
}

/**
 * A labelled field that opens a list to choose one item from. React Aria gives it arrow keys, typeahead, Escape
 * to close and focus return. The list portals into the sheet's popover host when it opens inside a sheet, else
 * into the shell's popover host, else the body.
 */
export function Select({ label, items, selectedKey, defaultSelectedKey, onSelectionChange, placeholder, name, description, errorMessage, isRequired, isDisabled, isOpen, defaultOpen, onOpenChange }: SelectProps) {
  const sheetHost = useContext(SheetPopoverContext);
  const shellHost = useShellOptional()?.overlayPopover;
  return (
    <AriaSelect
      className="a-select"
      value={selectedKey}
      defaultValue={defaultSelectedKey}
      onChange={(key) => onSelectionChange?.(key === null ? null : String(key))}
      placeholder={placeholder}
      name={name}
      isRequired={isRequired}
      isDisabled={isDisabled}
      isOpen={isOpen}
      defaultOpen={defaultOpen}
      onOpenChange={onOpenChange}
      isInvalid={errorMessage ? true : undefined}
      // As in TextField: a message from the caller must not become a browser error that stops the submit.
      validationBehavior={errorMessage ? 'aria' : undefined}
    >
      <Label className="a-select-label">{label}</Label>
      {description ? (
        <AriaText slot="description" className="a-select-description">
          {description}
        </AriaText>
      ) : null}
      <AriaButton className="a-select-trigger">
        <SelectValue className="a-select-value">
          {({ isPlaceholder, selectedText, defaultChildren }) => (isPlaceholder ? defaultChildren : selectedText)}
        </SelectValue>
        <Icon name="chevron-down" />
      </AriaButton>
      <FieldError className="a-select-error">{errorMessage || undefined}</FieldError>
      <Popover {...surfaceRoot('thick', 'a-select-popover')} UNSTABLE_portalContainer={sheetHost ?? shellHost ?? undefined} placement="bottom start" offset={6}>
        <ListBox className="a-select-list" items={items}>
          {(item) => (
            <ListBoxItem id={item.id} textValue={item.label} className="a-select-item">
              {({ isSelected }) => (
                <>
                  <span className="a-select-item-check">{isSelected ? <Icon name="check" /> : null}</span>
                  <span className="a-select-item-text">
                    {/* Plain text, not label and description slots, so the option's name is all of its visible text */}
                    <span className="a-select-item-label">{item.label}</span>
                    {item.description ? <span className="a-select-item-description">{item.description}</span> : null}
                  </span>
                </>
              )}
            </ListBoxItem>
          )}
        </ListBox>
      </Popover>
    </AriaSelect>
  );
}

Select.options = {};
