import { cdp } from 'vitest/browser';

/** Sets `property: value` on a throwaway probe in `body` and returns the computed `read` property. */
export function resolve(value: string, property = 'color', read = property): string {
  const el = document.createElement('div');
  el.style.setProperty(property, value);
  document.body.append(el);
  try {
    return getComputedStyle(el).getPropertyValue(read);
  } finally {
    el.remove();
  }
}

export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const rgbPattern = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/;
const srgbPattern = /^color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+%?))?\s*\)$/;

function alpha(text: string | undefined): number {
  if (text === undefined) return 1;
  return text.endsWith('%') ? Number.parseFloat(text) / 100 : Number.parseFloat(text);
}

/** Reads `rgb()`, `rgba()` and `color(srgb r g b / a)`, the forms Chromium reports. */
export function parseColor(css: string): Rgba {
  const text = css.trim();
  const rgb = rgbPattern.exec(text);
  if (rgb) {
    return { r: Number(rgb[1]), g: Number(rgb[2]), b: Number(rgb[3]), a: alpha(rgb[4]) };
  }
  const srgb = srgbPattern.exec(text);
  if (srgb) {
    return {
      r: Number(srgb[1]) * 255,
      g: Number(srgb[2]) * 255,
      b: Number(srgb[3]) * 255,
      a: alpha(srgb[4]),
    };
  }
  throw new Error(`Cannot parse color: ${css}`);
}

export async function emulateMedia(features: Record<string, string>): Promise<void> {
  await cdp().send('Emulation.setEmulatedMedia', {
    features: Object.entries(features).map(([name, value]) => ({ name, value })),
  });
}

// Chromium rejects maxTouchPoints 0, so "off" sends 1 with touch disabled.
export async function emulateTouch(on: boolean): Promise<void> {
  await cdp().send('Emulation.setTouchEmulationEnabled', { enabled: on, maxTouchPoints: on ? 5 : 1 });
}

export function setScheme(scheme: 'light' | 'dark'): void {
  document.documentElement.style.colorScheme = scheme;
}

/** Custom property names declared in a stylesheet's source text. */
export function tokenNames(css: string): string[] {
  const names = new Set<string>();
  for (const match of css.matchAll(/(?:^|[;{\s])(--[\w-]+)\s*:/g)) names.add(match[1]!);
  return [...names];
}
