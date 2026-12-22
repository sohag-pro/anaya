export const separatorInsets = ['none', 'inline'] as const;
export type SeparatorInset = (typeof separatorInsets)[number];

export interface SeparatorProps {
  inset?: SeparatorInset;
}

/** A hairline between groups. */
export function Separator({ inset = 'none' }: SeparatorProps) {
  return <hr className="a-separator" data-inset={inset} />;
}

Separator.options = { inset: separatorInsets } as const;
