import { defineGallery } from '../../gallery';
import { tones, type Tone } from '../../tones';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';
import { ProgressBar } from './ProgressBar';

export default [
  defineGallery({
    name: 'ProgressBar',
    options: ProgressBar.options,
    render: ({ color }) => (
      <ProgressBar
        value={0.6}
        label="Mission progress"
        tone={(tones as readonly string[]).includes(color) ? (color as Tone) : undefined}
        hue={(symbolHues as readonly string[]).includes(color) ? (color as SymbolHue) : undefined}
      />
    ),
  }),
];
