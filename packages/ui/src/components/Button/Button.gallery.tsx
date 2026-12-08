import { defineGallery } from '../../gallery';
import { Button, buttonOptions } from './Button';

const variants = buttonOptions.variant;

export default [
  defineGallery({
    name: 'Button',
    options: Button.options,
    onBackdrop: true,
    render: ({ variant, size, tone }) => (
      <Button variant={variant} size={size} tone={tone}>
        Approve and start
      </Button>
    ),
    extras: [
      {
        label: 'Icon only',
        render: () => (
          <>
            {variants.map((variant) => (
              <Button key={variant} variant={variant} icon="plus" label="New task" />
            ))}
          </>
        ),
      },
      { label: 'With an icon', render: () => <Button icon="check">Approve</Button> },
      { label: 'Disabled', render: () => <Button isDisabled>Approve and start</Button> },
      { label: 'Long label', render: () => <Button>{'Approve and start the weekly review of every open task'.repeat(3)}</Button> },
    ],
  }),
];
