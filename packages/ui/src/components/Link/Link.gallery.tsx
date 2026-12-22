import { defineGallery } from '../../gallery';
import { Text } from '../Text/Text';
import { Link } from './Link';

export default [
  defineGallery({
    name: 'Link',
    options: Link.options,
    onBackdrop: true,
    render: ({ variant }) =>
      variant === 'inline' ? (
        <Text>
          The invoice from Northwind is due Friday. <Link href="#invoice">Open the invoice</Link> to approve it.
        </Text>
      ) : (
        <Link variant="standalone" href="#tasks">
          Show all tasks
        </Link>
      ),
    extras: [
      {
        label: 'Standalone with an icon',
        render: () => (
          <Link variant="standalone" icon="plus" href="#new">
            New task
          </Link>
        ),
      },
      {
        label: 'Disabled',
        render: () => (
          <Link variant="standalone" isDisabled>
            Show all tasks
          </Link>
        ),
      },
      {
        label: 'Long label',
        render: () => (
          <Link variant="standalone" href="#long">
            {'Show every open task from the weekly review '.repeat(4)}
          </Link>
        ),
      },
    ],
  }),
];
