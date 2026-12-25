import { useId } from 'react';
import { ToggleButton, ToggleButtonGroup } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';

export interface SegmentedControlItem {
  id: string;
  label: string;
  icon?: IconName;
}

export interface SegmentedControlProps {
  /** Names the control. Read by screen readers, and shown above it when `isLabelVisible` is set. */
  label: string;
  isLabelVisible?: boolean;
  /** Two to five mutually exclusive views or values. */
  items: readonly SegmentedControlItem[];
  selectedKey?: string;
  defaultSelectedKey?: string;
  onSelectionChange?(key: string): void;
  isDisabled?: boolean;
}

/**
 * Two to five segments of which exactly one is selected, in the style of macOS: a capsule track with a raised
 * pill on the selected segment. The arrow keys move between segments and Space or Enter selects.
 */
export function SegmentedControl({ label, isLabelVisible = false, items, selectedKey, defaultSelectedKey, onSelectionChange, isDisabled }: SegmentedControlProps) {
  const labelId = useId();
  return (
    <div className="a-segmented-control">
      {isLabelVisible ? (
        <span className="a-segmented-control-label" id={labelId}>
          {label}
        </span>
      ) : null}
      <ToggleButtonGroup
        className="a-segmented-control-group"
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={selectedKey === undefined ? undefined : [selectedKey]}
        defaultSelectedKeys={defaultSelectedKey === undefined ? undefined : [defaultSelectedKey]}
        onSelectionChange={(keys) => {
          const [key] = keys;
          if (key !== undefined) onSelectionChange?.(String(key));
        }}
        isDisabled={isDisabled}
        aria-label={isLabelVisible ? undefined : label}
        aria-labelledby={isLabelVisible ? labelId : undefined}
      >
        {items.map((item) => (
          <ToggleButton key={item.id} id={item.id} className="a-segmented-control-segment">
            {item.icon ? <Icon name={item.icon} /> : null}
            <span className="a-segmented-control-segment-label">{item.label}</span>
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </div>
  );
}

SegmentedControl.options = {};
