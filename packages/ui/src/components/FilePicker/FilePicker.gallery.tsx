import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { FilePicker, type FilePickerProps } from './FilePicker';

const picker = (props: Partial<FilePickerProps> = {}) => (
  <Card>
    <FilePicker
      label="Attachments"
      description="Images, PDFs and videos, up to 50 MB each."
      allowsMultiple
      acceptedFileTypes={['image/*', 'application/pdf', 'video/*']}
      onSelect={() => {}}
      {...props}
    />
  </Card>
);

export default [
  defineGallery({
    name: 'FilePicker',
    options: FilePicker.options,
    render: () => picker(),
    extras: [
      { label: 'With an error', render: () => picker({ errorMessage: 'That file is larger than 50 MB.' }) },
      { label: 'Disabled', render: () => picker({ isDisabled: true }) },
    ],
  }),
];
