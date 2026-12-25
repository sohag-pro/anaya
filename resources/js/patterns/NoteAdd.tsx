import { useState, type FormEvent } from 'react';
import { router, usePage } from '@inertiajs/react';
import {
  Banner,
  Button,
  FilePicker,
  Form,
  FormRow,
  FormSection,
  List,
  ListRow,
  Sheet,
  Stack,
  TextArea,
} from '@anaya/ui';
import { formatBytes } from '@/domain/notes';

interface Props {
  isOpen: boolean;
  /** Where the files and text go, such as `/notes/12/add`. */
  action: string;
  title: string;
  /** Shown when adding to a standalone note, which becomes a packet. */
  warning?: string;
  onClose(): void;
}

/** Adds files or text beside a note or into a packet. */
export function NoteAdd({ isOpen, action, title, warning, onClose }: Props) {
  return (
    <Sheet isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title={title} size="lg">
      {isOpen ? <AddForm action={action} warning={warning} onClose={onClose} /> : null}
    </Sheet>
  );
}

function AddForm({ action, warning, onClose }: { action: string; warning?: string; onClose(): void }) {
  const errors = (usePage().props.errors ?? {}) as Record<string, string>;
  const [files, setFiles] = useState<File[]>([]);
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const count = files.length + (text.trim() ? 1 : 0);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!count) return;
    const data = new FormData();
    files.forEach((file) => data.append('files[]', file));
    if (text.trim()) data.append('text', text);
    setBusy(true);
    router.post(action, data, { onSuccess: onClose, onFinish: () => setBusy(false) });
  };

  return (
    <Form aria-label="Add" onSubmit={submit} validationErrors={errors}>
      <Stack gap="lg">
        {warning ? <Banner tone="info">{warning}</Banner> : null}
        <FilePicker
          label="Files"
          allowsMultiple
          onSelect={(picked) => setFiles((current) => [...current, ...picked].slice(0, 20))}
          errorMessage={errors.files}
        />
        {files.length ? (
          <List>
            {files.map((file, index) => (
              <ListRow
                key={`${file.name}:${index}`}
                title={file.name}
                subtitle={formatBytes(file.size)}
                trailing={
                  <Button
                    size="sm"
                    variant="plain"
                    onPress={() => setFiles((current) => current.filter((_, at) => at !== index))}
                  >
                    Remove
                  </Button>
                }
              />
            ))}
          </List>
        ) : null}
        <FormSection>
          <FormRow>
            <TextArea label="Text" name="text" rows={5} value={text} errorMessage={errors.text} onChange={setText} />
          </FormRow>
        </FormSection>
        <FormRow variant="actions">
          <Button variant="plain" onPress={onClose}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" isDisabled={!count} isPending={busy}>
            {count > 1 ? `Add ${count}` : 'Add'}
          </Button>
        </FormRow>
      </Stack>
    </Form>
  );
}
