import { useEffect, useId, useRef } from 'react';
import { DropZone, FileTrigger, isFileDropItem, Text as AriaText, type DropZoneProps } from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import { Button } from '../Button/Button';

export interface FilePickerProps {
  /** What to add, such as "Attachments". It names the drop target. */
  label: string;
  /** Help text under the label, such as the accepted kinds and the size limit. */
  description?: string;
  allowsMultiple?: boolean;
  /** MIME types (`image/png`), wildcards (`image/*`) or extensions (`.pdf`). Drops of other files are ignored. */
  acceptedFileTypes?: string[];
  /** Called with the chosen or dropped files. Never called with an empty list. */
  onSelect(files: File[]): void;
  /** Marks the picker invalid and shows this under it. */
  errorMessage?: string;
  isDisabled?: boolean;
}

/** Whether a file matches one of the accepted types. With no list, every file does. */
export function accepts(file: Pick<File, 'name' | 'type'>, acceptedFileTypes?: readonly string[]): boolean {
  if (!acceptedFileTypes || acceptedFileTypes.length === 0) return true;
  const type = file.type.toLowerCase();
  const name = file.name.toLowerCase();
  return acceptedFileTypes.some((raw) => {
    const accepted = raw.trim().toLowerCase();
    if (accepted.startsWith('.')) return name.endsWith(accepted);
    if (accepted.endsWith('/*')) return type.startsWith(accepted.slice(0, -1));
    return type === accepted;
  });
}

/**
 * A drop target with a "Choose files" button. Keyboard and screen-reader users choose with the button, or focus the
 * drop target and paste. It does not list the chosen files: the caller does.
 */
export function FilePicker({ label, description, allowsMultiple, acceptedFileTypes, onSelect, errorMessage, isDisabled }: FilePickerProps) {
  const descriptionId = useId();
  const errorId = useId();
  const describedBy = [description ? descriptionId : null, errorMessage ? errorId : null].filter(Boolean).join(' ') || undefined;

  const zoneRef = useRef<HTMLDivElement>(null);

  // React Aria puts the drop target's name on a hidden button that screen readers and the keyboard reach, and
  // does not pass aria-describedby through, so the description and the error go on that button here.
  useEffect(() => {
    const dropButton = zoneRef.current?.querySelector('button');
    if (!dropButton) return;
    if (describedBy) dropButton.setAttribute('aria-describedby', describedBy);
    else dropButton.removeAttribute('aria-describedby');
  }, [describedBy]);

  const deliver = (files: File[]) => {
    const kept = files.filter((file) => accepts(file, acceptedFileTypes));
    const chosen = allowsMultiple ? kept : kept.slice(0, 1);
    if (chosen.length > 0) onSelect(chosen);
  };

  const onDrop: DropZoneProps['onDrop'] = async (event) => {
    deliver(await Promise.all(event.items.filter(isFileDropItem).map((item) => item.getFile())));
  };

  return (
    <div className="a-file-picker" data-disabled={isDisabled || undefined}>
      <DropZone
        ref={zoneRef}
        className="a-file-picker-zone"
        isDisabled={isDisabled}
        aria-label="Drop files"
        data-invalid={errorMessage ? true : undefined}
        getDropOperation={(_types, allowed) => (allowed.includes('copy') ? 'copy' : (allowed[0] ?? 'cancel'))}
        onDrop={onDrop}
      >
        <Icon name="upload" />
        <AriaText slot="label" className="a-file-picker-label">
          {label}
        </AriaText>
        {description ? (
          <span id={descriptionId} className="a-file-picker-description">
            {description}
          </span>
        ) : null}
        <FileTrigger
          allowsMultiple={allowsMultiple}
          acceptedFileTypes={acceptedFileTypes}
          onSelect={(list) => deliver(list ? Array.from(list) : [])}
        >
          <Button variant="tinted" size="sm" isDisabled={isDisabled}>
            Choose files
          </Button>
        </FileTrigger>
        <span className="a-file-picker-hint">or drop them here</span>
      </DropZone>
      {errorMessage ? (
        <span id={errorId} className="a-file-picker-error">
          {errorMessage}
        </span>
      ) : null}
    </div>
  );
}

FilePicker.options = {};
