import type { GalleryEntry } from '@anaya/ui/gallery';

const modules = import.meta.glob<GalleryEntry[]>('../src/**/*.gallery.tsx', { eager: true, import: 'default' });

/** Every component's gallery entries, in the order of their files. */
export const entries: GalleryEntry[] = Object.values(modules).flat();
