import { Children, Fragment, isValidElement, type CSSProperties, type ReactNode } from 'react';

export const ratios = ['1:1', '2:1', '1:2', '3:2', '1:1:1'] as const;
export type Ratio = (typeof ratios)[number];

/** Children.toArray keeps a fragment as one child, so unwrap fragments to count real columns. */
function flatten(children: ReactNode): ReactNode[] {
  return Children.toArray(children).flatMap((child) =>
    isValidElement<{ children?: ReactNode }>(child) && child.type === Fragment ? flatten(child.props.children) : [child],
  );
}

export function Columns({ ratio = '1:1', children }: { ratio?: Ratio; children: ReactNode }) {
  const grows = ratio.split(':').map(Number);
  return (
    <div className="a-columns" data-ratio={ratio}>
      {flatten(children).map((child, index) => (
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
