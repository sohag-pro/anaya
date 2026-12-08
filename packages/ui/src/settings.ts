/** The settings contract (§6.8). The server renders the same attributes in step 4. */
export const accents = ['blue', 'purple', 'pink', 'red', 'orange', 'yellow', 'green', 'graphite'] as const;
export type Accent = (typeof accents)[number];

export const textSizes = ['smaller', 'default', 'larger', 'largest'] as const;
export type TextSize = (typeof textSizes)[number];

export type Appearance = 'system' | 'light' | 'dark';

export interface UiSettings {
  appearance: Appearance;
  accent: Accent;
  textSize: TextSize;
  reduceTransparency: boolean;
  increaseContrast: boolean;
  reduceMotion: boolean;
}

const schemeContent: Record<Appearance, string> = { system: 'light dark', light: 'light', dark: 'dark' };

function setAttribute(root: HTMLElement, name: string, value: string | null): void {
  if (value === null) root.removeAttribute(name);
  else root.setAttribute(name, value);
}

/** Writes the settings to the document: the color-scheme meta and the data attributes on `<html>`. */
export function applySettings(settings: UiSettings, doc: Document = document): void {
  const root = doc.documentElement;
  let meta = doc.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (!meta) {
    meta = doc.createElement('meta');
    meta.name = 'color-scheme';
    doc.head.append(meta);
  }
  meta.content = schemeContent[settings.appearance];
  setAttribute(root, 'data-accent', settings.accent === 'blue' ? null : settings.accent);
  setAttribute(root, 'data-text-size', settings.textSize === 'default' ? null : settings.textSize);
  setAttribute(root, 'data-transparency', settings.reduceTransparency ? 'reduced' : null);
  setAttribute(root, 'data-contrast', settings.increaseContrast ? 'more' : null);
  setAttribute(root, 'data-motion', settings.reduceMotion ? 'reduced' : null);
}
