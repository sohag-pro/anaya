import { defineGallery } from '../../gallery';
import { tones, type Tone } from '../../tones';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';
import { StatusLabel } from './StatusLabel';

export default [
  defineGallery({
    name: 'StatusLabel',
    options: StatusLabel.options,
    render: ({ color, live }) => (
      <StatusLabel
        label="Building"
        tone={(tones as readonly string[]).includes(color) ? (color as Tone) : undefined}
        hue={(symbolHues as readonly string[]).includes(color) ? (color as SymbolHue) : undefined}
        live={live === 'live'}
      />
    ),
  }),
];
