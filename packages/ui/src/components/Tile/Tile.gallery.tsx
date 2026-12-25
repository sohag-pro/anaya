import { defineGallery } from '../../gallery';
import { Grid } from '../../layout/Grid';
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
        <Grid min="sm">
          <Tile
            symbol={<Symbol icon="power" hue="green" />}
            label="Power"
            value="On grid"
            status={<Dot tone="success" />}
            detail="231 V. Backup battery ready."
          />
          <Tile
            symbol={<Symbol icon="internet" hue="blue" />}
            label="Internet"
            value="Online"
            status={<Dot tone="success" />}
            detail="A link to the module"
            href="#internet"
          />
        </Grid>
      </Card>
    ),
  }),
];
