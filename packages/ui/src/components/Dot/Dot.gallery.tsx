import { defineGallery } from '../../gallery';
import { Dot, dotTones, type DotTone } from './Dot';

const isTone = (color: string): color is DotTone => (dotTones as readonly string[]).includes(color);

export default [
  defineGallery({
    name: 'Dot',
    options: Dot.options,
    onBackdrop: true,
    render: ({ color, live }) =>
      isTone(color) ? <Dot tone={color} live={live === 'live'} /> : <Dot hue={color as never} live={live === 'live'} />,
  }),
];
