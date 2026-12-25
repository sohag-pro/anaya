import { defineGallery } from '../../gallery';
import { TextArea } from './TextArea';

export default [
  defineGallery({
    name: 'TextArea',
    options: TextArea.options,
    render: () => <TextArea label="Notes" placeholder="Pick up the spare key from Sam on Friday." />,
    extras: [
      {
        label: 'With a description',
        render: () => (
          <TextArea
            label="Message"
            description="Sent with the reminder. Keep it short."
            rows={2}
            defaultValue="Bring the folder with the warranty papers."
          />
        ),
      },
      {
        label: 'Invalid',
        render: () => <TextArea label="Reason" name="reason" errorMessage="Say why you are closing this review." />,
      },
      {
        label: 'Disabled',
        render: () => <TextArea label="Notes" defaultValue="Archived with the trip to the coast." isDisabled />,
      },
    ],
  }),
];
