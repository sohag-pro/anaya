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
  SegmentedControl,
  Sheet,
  Stack,
  Text,
  TextArea,
  TextField,
} from '@anaya/ui';
import { formatBytes } from '@/domain/notes';

export type CaptureTab = 'file' | 'link' | 'text';

export interface CaptureSeed {
  tab: CaptureTab;
  files?: File[];
  url?: string;
  text?: string;
}

interface Props {
  seed: CaptureSeed | null;
  onClose(): void;
}

const MAX_FILES = 20;
const MAX_BYTES = 40 * 1024 * 1024;

/** The capture sheet: files, a link or pasted text, with the owner's own notes. */
export function NoteCapture({ seed, onClose }: Props) {
  return (
    <Sheet isOpen={seed !== null} onOpenChange={(open) => !open && onClose()} title="Add to Notes" size="lg">
      {seed ? <CaptureForm seed={seed} onClose={onClose} /> : null}
    </Sheet>
  );
}

function CaptureForm({ seed, onClose }: { seed: CaptureSeed; onClose(): void }) {
  const errors = (usePage().props.errors ?? {}) as Record<string, string>;
  const [tab, setTab] = useState<CaptureTab>(seed.tab);
  const [files, setFiles] = useState<File[]>(seed.files ?? []);
  const [url, setUrl] = useState(seed.url ?? '');
  const [text, setText] = useState(seed.text ?? '');
  const [mine, setMine] = useState('');
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [busy, setBusy] = useState(false);

  const tooBig = files.filter((file) => file.size > MAX_BYTES);
  const grouped = files.length > 1 || title.trim() !== '';
  const ready =
    tab === 'file'
      ? files.length > 0 && files.length <= MAX_FILES && tooBig.length === 0
      : tab === 'link'
        ? /^https?:\/\/\S+$/i.test(url.trim())
        : text.trim() !== '';

  const add = (picked: File[]) => {
    setFiles((current) => {
      const seen = new Set(current.map((file) => `${file.name}:${file.size}`));
      return [...current, ...picked.filter((file) => !seen.has(`${file.name}:${file.size}`))];
    });
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!ready) return;
    const data = new FormData();
    if (tab === 'file') {
      files.forEach((file) => data.append('files[]', file));
      if (title.trim()) data.append('title', title.trim());
      if (description.trim()) data.append('description', description.trim());
    } else if (tab === 'link') {
      data.append('url', url.trim());
    } else {
      data.append('text', text);
    }
    if (mine.trim()) data.append('user_notes', mine.trim());
    setBusy(true);
    router.post('/notes', data, { onSuccess: onClose, onFinish: () => setBusy(false) });
  };

  return (
    <Form aria-label="Add to Notes" onSubmit={submit} validationErrors={errors}>
      <Stack gap="lg">
        <SegmentedControl
          label="What to add"
          items={[
            { id: 'file', label: 'Files' },
            { id: 'link', label: 'Link' },
            { id: 'text', label: 'Text' },
          ]}
          selectedKey={tab}
          onSelectionChange={(key) => setTab(key as CaptureTab)}
        />

        {tab === 'file' ? (
          <Stack gap="md">
            <FilePicker
              label="Files"
              description="Photos, screenshots, PDFs, Word files and text, up to 40 MB each."
              allowsMultiple
              onSelect={add}
              errorMessage={errors.files}
            />
            {files.length ? (
              <List>
                {files.map((file, index) => (
                  <ListRow
                    key={`${file.name}:${file.size}`}
                    title={file.name}
                    subtitle={file.size > MAX_BYTES ? 'Over 40 MB, so it can’t be added' : formatBytes(file.size)}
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
            {files.length > MAX_FILES ? (
              <Banner tone="critical">Add at most {MAX_FILES} files at a time.</Banner>
            ) : null}
            {files.length ? (
              <FormSection
                title={grouped ? 'Kept together' : undefined}
                footer={
                  grouped
                    ? 'These become one packet, with its own summary and search entry.'
                    : 'Give it a group name to start a packet you can add more to.'
                }
              >
                <FormRow>
                  <TextField
                    label="Group name"
                    name="title"
                    placeholder={
                      files.length > 1 ? `${files[0]?.name ?? 'Files'} + ${files.length - 1} more` : 'Optional'
                    }
                    value={title}
                    onChange={setTitle}
                  />
                </FormRow>
                {grouped ? (
                  <FormRow>
                    <TextArea
                      label="What they’re about"
                      name="description"
                      rows={3}
                      value={description}
                      onChange={setDescription}
                    />
                  </FormRow>
                ) : null}
              </FormSection>
            ) : null}
          </Stack>
        ) : null}

        {tab === 'link' ? (
          <FormSection footer="Public pages only. Pages behind a sign-in can’t be read.">
            <FormRow>
              <TextField
                label="Link"
                name="url"
                type="url"
                autoFocus
                placeholder="https://"
                value={url}
                errorMessage={errors.url}
                onChange={setUrl}
              />
            </FormRow>
          </FormSection>
        ) : null}

        {tab === 'text' ? (
          <FormSection>
            <FormRow>
              <TextArea
                label="Text"
                name="text"
                rows={8}
                autoFocus
                description="Notes, a message, a snippet of a log: anything you want to find again."
                value={text}
                errorMessage={errors.text}
                onChange={setText}
              />
            </FormRow>
          </FormSection>
        ) : null}

        <FormSection footer="Your own words are searchable too.">
          <FormRow>
            <TextArea
              label="My notes"
              name="user_notes"
              rows={3}
              placeholder="Why it matters, who it’s for, what to do next"
              value={mine}
              errorMessage={errors.user_notes}
              onChange={setMine}
            />
          </FormRow>
        </FormSection>

        <Text variant="footnote" color="secondary">
          Anaya reads it, writes a title, summary and tags, and indexes it for search. Personal details are hidden
          before any of it reaches a model.
        </Text>
        <FormRow variant="actions">
          <Button variant="plain" onPress={onClose}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" isDisabled={!ready} isPending={busy}>
            {tab === 'file' && files.length > 1 ? `Add ${files.length} files` : 'Add'}
          </Button>
        </FormRow>
      </Stack>
    </Form>
  );
}
