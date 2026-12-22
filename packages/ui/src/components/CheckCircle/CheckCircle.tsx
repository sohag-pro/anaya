import { ToggleButton } from 'react-aria-components';
import { Icon } from '../../icons/Icon';

export interface CheckCircleProps {
  checked: boolean;
  onChange(next: boolean): void;
  /** The accessible name, such as the task it completes. */
  label: string;
}

/** A round toggle. Checked, it fills with the accent and shows a check. */
export function CheckCircle({ checked, onChange, label }: CheckCircleProps) {
  return (
    <ToggleButton className="a-check-circle" isSelected={checked} onChange={onChange} aria-label={label}>
      {checked ? <Icon name="check" /> : null}
    </ToggleButton>
  );
}

CheckCircle.options = {};
