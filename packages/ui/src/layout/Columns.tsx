import { Children, type CSSProperties, type ReactNode } from 'react';

export const ratios = ['1:1', '2:1', '1:2', '3:2', '1:1:1'] as const;
export type Ratio = (typeof ratios)[number];

export function Columns({ ratio = '1:1', children }: { ratio?: Ratio; children: ReactNode }) {
  const grows = ratio.split(':').map(Number);
  return (
    <div className="a-columns" data-ratio={ratio}>
      {Children.toArray(children).map((child, index) => (
        <div
          className="a-columns-column"
          style={{ '--_grow': grows[index] ?? 1 } as CSSProperties}
          key={index}
        >
          {child}
        </div>
      ))}
    </div>
  );
}

Columns.options = { ratio: ratios };
