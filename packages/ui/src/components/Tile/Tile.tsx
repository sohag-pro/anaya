import type { ReactNode } from 'react';
import { surfaceRoot } from '../Surface/surface-root';
import { Text } from '../Text/Text';

export interface TileProps {
  /** Usually a `Symbol`. */
  symbol: ReactNode;
  label: string;
  value: ReactNode;
  detail?: ReactNode;
  /** Rendered beside the value, usually a `Dot`. */
  status?: ReactNode;
}

/** A metric block for the Overview: a symbol, a label, a value with an optional status, and a detail line. */
export function Tile({ symbol, label, value, detail, status }: TileProps) {
  return (
    <div {...surfaceRoot('inset', 'a-tile')}>
      <span className="a-tile-symbol">{symbol}</span>
      <span className="a-tile-label">
        <Text variant="footnote">{label}</Text>
      </span>
      <div className="a-tile-value">
        <span>{value}</span>
        {status ? <span className="a-tile-status">{status}</span> : null}
      </div>
      {detail ? (
        <span className="a-tile-detail">
          <Text variant="footnote">{detail}</Text>
        </span>
      ) : null}
    </div>
  );
}

Tile.options = {};
