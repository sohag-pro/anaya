import { Fragment, type ReactNode } from 'react';
import { defineGallery } from '../../gallery';
import { Row } from '../../layout/Row';
import { Card } from '../Card/Card';
import { Button, buttonOptions, type ButtonVariant } from './Button';

const variants = buttonOptions.variant;

/** Tinted buttons are card actions, so they sit on a card. Every other variant sits on the backdrop. */
function placed(variant: ButtonVariant, button: ReactNode): ReactNode {
  if (variant !== 'tinted') return button;
  return (
    <Card>
      <Row>{button}</Row>
    </Card>
  );
}

export default [
  defineGallery({
    name: 'Button',
    options: Button.options,
    onBackdrop: true,
    render: ({ variant, size, tone }) =>
      placed(
        variant,
        <Button variant={variant} size={size} tone={tone}>
          Approve and start
        </Button>,
      ),
    extras: [
      {
        label: 'Icon only',
        render: () => (
          <Row gap="sm" wrap>
            {variants.map((variant) => (
              <Fragment key={variant}>{placed(variant, <Button variant={variant} icon="plus" label="New task" />)}</Fragment>
            ))}
          </Row>
        ),
      },
      { label: 'With an icon', render: () => <Button icon="check">Approve</Button> },
      { label: 'Disabled', render: () => <Button isDisabled>Approve and start</Button> },
      { label: 'Long label', render: () => <Button>{'Approve and start the weekly review of every open task'.repeat(3)}</Button> },
    ],
  }),
];
