import { defineGallery } from '../../gallery';
import { tones, type Tone } from '../../tones';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';
import { ProgressRing } from './ProgressRing';

export default [
  defineGallery({
    name: 'ProgressRing',
    options: ProgressRing.options,
    render: ({ color }) => (
      <ProgressRing
        value={0.62}
        caption="62%"
        label="Weekly usage"
        tone={(tones as readonly string[]).includes(color) ? (color as Tone) : undefined}
        hue={(symbolHues as readonly string[]).includes(color) ? (color as SymbolHue) : undefined}
      />
    ),
  }),
];
