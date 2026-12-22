import type { AnyGalleryEntry, GalleryEntry } from '@anaya/ui/gallery';
import { screens } from './screens';

const modules = import.meta.glob<GalleryEntry[]>('../src/**/*.gallery.tsx', { eager: true, import: 'default' });

/** Every component's gallery entries, in the order of their files. */
export const entries: GalleryEntry[] = Object.values(modules).flat();

/** Every entry: the components, then the screens. */
export const allEntries: AnyGalleryEntry[] = [...entries, ...screens];
