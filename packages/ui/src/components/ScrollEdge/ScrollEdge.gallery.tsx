import { defineGallery } from '../../gallery';
import { ScrollEdge } from './ScrollEdge';

export default [
  defineGallery({
    name: 'ScrollEdge',
    options: ScrollEdge.options,
    onBackdrop: true,
    // Standalone there is no shell to publish the scroll position, so the strip stays hidden until it has one.
    render: ({ position }) => <ScrollEdge position={position} />,
  }),
];
