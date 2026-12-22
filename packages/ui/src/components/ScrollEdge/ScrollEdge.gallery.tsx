import { defineGallery } from '../../gallery';
import { ScrollEdge } from './ScrollEdge';

export default [
  defineGallery({
    name: 'ScrollEdge',
    options: ScrollEdge.options,
    onBackdrop: true,
    render: ({ position }) => <ScrollEdge position={position} />,
  }),
];
