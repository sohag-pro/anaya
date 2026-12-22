import { defineGallery } from '../../gallery';
import { Badge } from './Badge';

export default [
  defineGallery({
    name: 'Badge',
    options: Badge.options,
    onBackdrop: true,
    render: ({ tone }) => <Badge tone={tone}>5</Badge>,
  }),
];
