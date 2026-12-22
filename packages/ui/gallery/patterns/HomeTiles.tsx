import { Grid, Symbol, Tile } from '@anaya/ui';
import type { HomeTileRow } from '../content/overview';

export function HomeTiles({ rows }: { rows: HomeTileRow[] }) {
  return (
    <Grid min="sm">
      {rows.map((row) => (
        <Tile key={row.id} symbol={<Symbol icon={row.icon} hue={row.hue} />} label={row.label} value={row.value} detail={row.detail} />
      ))}
    </Grid>
  );
}
