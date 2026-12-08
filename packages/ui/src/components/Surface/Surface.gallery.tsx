import { defineGallery } from '../../gallery';
import { Text } from '../Text/Text';
import { Surface } from './Surface';

export default [
  defineGallery({
    name: 'Surface',
    options: Surface.options,
    onBackdrop: true,
    render: ({ material }) => (
      <Surface material={material}>
        <Text>Three decisions are waiting for you</Text>
      </Surface>
    ),
  }),
];
