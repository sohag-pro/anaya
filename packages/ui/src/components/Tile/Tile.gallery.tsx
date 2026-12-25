import { defineGallery } from '../../gallery';
import { Card } from '../Card/Card';
import { Dot } from '../Dot/Dot';
import { Symbol } from '../Symbol/Symbol';
import { Tile } from './Tile';

export default [
  defineGallery({
    name: 'Tile',
    options: Tile.options,
    render: () => (
      <Card>
        <Tile
          symbol={<Symbol icon="power" hue="green" />}
          label="Power"
          value="On grid"
          status={<Dot tone="success" />}
          detail="231 V. Backup battery ready."
        />
      </Card>
    ),
  }),
  defineGallery({
    name: 'Tile, as a link',
    options: Tile.options,
    render: () => (
      <Card>
        <Tile
          symbol={<Symbol icon="power" hue="green" />}
          label="Power"
          value="On grid"
          status={<Dot tone="success" />}
          detail="231 V. Backup battery ready."
          href="#power"
        />
      </Card>
    ),
  }),
];
