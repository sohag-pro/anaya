import type { ScreenEntry } from '@anaya/ui/gallery';

const modules = import.meta.glob<ScreenEntry>(['./screens/*.tsx', '!./screens/*.test.tsx'], { eager: true, import: 'default' });

/** The screen in each file under screens/, in the order of the files. */
export const screens: ScreenEntry[] = Object.values(modules);
