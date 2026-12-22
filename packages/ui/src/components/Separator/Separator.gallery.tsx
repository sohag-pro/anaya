import { defineGallery } from '../../gallery';
import { Separator } from './Separator';

export default [
  defineGallery({
    name: 'Separator',
    options: Separator.options,
    onBackdrop: true,
    render: ({ inset }) => <Separator inset={inset} />,
  }),
];
