import { defineGallery } from '../../gallery';
import { Logo } from './Logo';

export default [
  defineGallery({
    name: 'Logo',
    options: Logo.options,
    onBackdrop: true,
    render: ({ size }) => <Logo size={size} label="Anaya" />,
  }),
];
