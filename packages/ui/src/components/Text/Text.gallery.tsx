import { defineGallery } from '../../gallery';
import { Text } from './Text';

export default [
  defineGallery({
    name: 'Text',
    options: Text.options,
    render: ({ variant, color }) => (
      <Text variant={variant} color={color}>
        Three decisions are waiting for you
      </Text>
    ),
  }),
];
