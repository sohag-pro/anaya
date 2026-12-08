import type { ReactNode } from 'react';

export type OptionLists = Readonly<Record<string, readonly string[]>>;

export type Combo<O extends OptionLists> = { -readonly [K in keyof O]: O[K][number] };

/** The cartesian product of the option lists. The first key varies slowest. */
export function combinations<O extends OptionLists>(options: O): Combo<O>[] {
  let result: Record<string, string>[] = [{}];
  for (const [key, values] of Object.entries(options)) {
    result = result.flatMap((partial) => values.map((value) => ({ ...partial, [key]: value })));
  }
  return result as Combo<O>[];
}

/** `key=value` pairs sorted by key and joined with commas. */
export function comboKey(combo: Readonly<Record<string, string>>): string {
  return Object.entries(combo)
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([key, value]) => `${key}=${value}`)
    .join(',');
}

export interface GalleryEntry<O extends OptionLists = OptionLists> {
  name: string;
  options: O;
  render(combo: Combo<O>): ReactNode;
  extras?: readonly { label: string; render(): ReactNode }[];
  onBackdrop?: boolean;
}

export function defineGallery<O extends OptionLists>(entry: GalleryEntry<O>): GalleryEntry<O> {
  return entry;
}
