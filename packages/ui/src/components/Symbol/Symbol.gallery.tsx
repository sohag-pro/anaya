import { defineGallery } from '../../gallery';
import { Symbol } from './Symbol';

export default [
  defineGallery({
    name: 'Symbol',
    options: Symbol.options,
    onBackdrop: true,
    render: ({ hue, size, shape }) => <Symbol icon="missions" hue={hue} size={size} shape={shape} />,
  }),
];
