import { defineGallery } from '../../gallery';
import type { Tone } from '../../tones';
import { Card } from '../Card/Card';
import { Symbol } from '../Symbol/Symbol';
import { Tile } from '../Tile/Tile';
import { Sparkline } from './Sparkline';

/** Fictional battery charge over the last hour, one reading every 5 minutes, with one missed reading. */
export const sampleCharge = [92, 92, 91.5, 91, 90, 89, 88.5, null, 86, 84.5, 83, 82, 81];

export default [
  defineGallery({
    name: 'Sparkline',
    options: Sparkline.options,
    render: ({ tone }) => (
      <Card>
        <Tile
          symbol={<Symbol icon="power" hue="green" />}
          label="Backup battery"
          value="81%"
          detail={
            <>
              <Sparkline label="Charge, falling over the last hour" points={sampleCharge} tone={tone === 'default' ? undefined : (tone as Tone)} />{' '}
              Down 11% in an hour
            </>
          }
        />
      </Card>
    ),
  }),
];
