import { describe, expect, test } from 'vitest';
import { composite, closestPassing, contrastRatio, saturate } from './contrast';
import { parseColor, resolve, type Rgba } from './css';
import { accents, applySettings, type UiSettings } from '../src/settings';

const hues = ['blue', 'green', 'orange', 'red', 'purple', 'teal', 'indigo', 'yellow', 'pink', 'mint', 'brown', 'gray'] as const;
const tones = ['neutral', 'info', 'success', 'warning', 'critical'] as const;
const backdrops = ['base', '1', '2', '3', '4'] as const;

const modes = {
  default: { reduceTransparency: false, increaseContrast: false },
  reduceTransparency: { reduceTransparency: true, increaseContrast: false },
  increaseContrast: { reduceTransparency: false, increaseContrast: true },
} as const;

const white: Rgba = { r: 255, g: 255, b: 255, a: 1 };

/** Reads a color token. A fully transparent result means the token is missing or invalid, so it throws. */
function read(token: string): Rgba {
  const color = parseColor(resolve(`var(${token})`, 'background-color'));
  if (color.a === 0) throw new Error(`${token} resolved to a fully transparent color: missing or invalid token`);
  return color;
}

function readOpaque(token: string): Rgba {
  const color = read(token);
  if (color.a !== 1) throw new Error(`${token} must be opaque, got alpha ${color.a}`);
  return color;
}

/** The glass saturation from `--material-saturate` (for example 175% gives 1.75), read from the token. */
function readSaturation(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue('--material-saturate').trim();
  const amount = raw.endsWith('%') ? Number.parseFloat(raw) / 100 : Number.parseFloat(raw);
  if (!Number.isFinite(amount)) throw new Error(`--material-saturate is not a number: "${raw}"`);
  return amount;
}

interface Surface {
  name: string;
  color: Rgba;
}

interface Surfaces {
  backdrop: Surface[];
  clear: Surface[];
  regular: Surface[];
  thick: Surface[];
  inset: Surface[];
  selection: Surface[];
}

/**
 * With `saturation` set (default mode, where the glass filter is active), each glass surface sits over the
 * raw backdrop and over the backdrop saturated in gamma sRGB and in linear light. Blur is ignored.
 */
function buildSurfaces(saturation: number | null): Surfaces {
  const backdrop = backdrops.map((n) => ({ name: `backdrop-${n}`, color: readOpaque(`--backdrop-${n}`) }));
  const glassBases: Surface[] =
    saturation === null
      ? backdrop
      : backdrop.flatMap((b) => [
          b,
          { name: `${b.name} saturated (srgb)`, color: saturate(b.color, saturation, 'srgb') },
          { name: `${b.name} saturated (linear)`, color: saturate(b.color, saturation, 'linear') },
        ]);
  const over = (token: string, label: string, bases: Surface[]): Surface[] =>
    bases.map((b) => ({ name: `${label}/${b.name}`, color: composite(read(token), b.color) }));
  const clear = over('--material-clear', 'clear', glassBases);
  const regular = over('--material-regular', 'regular', glassBases);
  const thick = over('--material-thick', 'thick', glassBases);
  return {
    backdrop,
    clear,
    regular,
    thick,
    inset: over('--material-inset', 'inset', regular),
    selection: over('--selection-fill', 'selection', clear),
  };
}

function check(
  failures: string[],
  prefix: string,
  token: string,
  fg: Rgba,
  surfaces: Surface[],
  minimum: number,
): void {
  for (const surface of surfaces) {
    const ratio = contrastRatio(composite(fg, surface.color), surface.color);
    if (ratio < minimum) failures.push(`${prefix} ${token} on ${surface.name}: ${ratio.toFixed(2)}`);
  }
}

/** Tint composited over each base surface, as a new surface list. */
function tinted(tint: Rgba, bases: Surface[], label: string): Surface[] {
  return bases.map((b) => ({ name: `${label} over ${b.name}`, color: composite(tint, b.color) }));
}

const base: UiSettings = {
  appearance: 'light',
  accent: 'blue',
  textSize: 'default',
  reduceTransparency: false,
  increaseContrast: false,
  reduceMotion: false,
};

describe('contrast gate', () => {
  test('text, inks, solids and borders pass on every surface', () => {
    const failures: string[] = [];
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const prefix = `${appearance} ${mode}`;
        applySettings({ ...base, appearance, ...flags });
        const saturation = mode === 'default' ? readSaturation() : null;
        const s = buildSurfaces(saturation);
        const everySurface = [...s.backdrop, ...s.clear, ...s.regular, ...s.thick, ...s.inset, ...s.selection];
        const materials = [...s.clear, ...s.regular, ...s.thick, ...s.inset];
        const inkSurfaces = [...s.backdrop, ...materials];
        const tintBases = materials;

        check(failures, prefix, '--text-primary', read('--text-primary'), everySurface, 4.5);
        check(failures, prefix, '--text-secondary', read('--text-secondary'), everySurface, 4.5);

        for (const hue of hues) {
          const ink = read(`--ink-${hue}`);
          check(failures, prefix, `--ink-${hue}`, ink, inkSurfaces, 4.5);
          check(failures, prefix, `--ink-${hue} (tint)`, ink, tinted(read(`--tint-${hue}`), tintBases, 'tint'), 4.5);
        }
        for (const tone of tones) {
          const ink = read(`--tone-${tone}-ink`);
          check(failures, prefix, `--tone-${tone}-ink`, ink, inkSurfaces, 4.5);
          check(failures, prefix, `--tone-${tone}-ink (tint)`, ink, tinted(read(`--tone-${tone}-tint`), tintBases, 'tint'), 4.5);
        }

        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const surfaces = buildSurfaces(saturation);
          const all = [
            ...surfaces.backdrop,
            ...surfaces.clear,
            ...surfaces.regular,
            ...surfaces.thick,
            ...surfaces.inset,
            ...surfaces.selection,
          ];
          const accentPrefix = `${prefix} accent ${accent}`;
          check(failures, accentPrefix, '--accent-ink', read('--accent-ink'), all, 4.5);
          check(
            failures,
            accentPrefix,
            '--accent-ink (tint)',
            read('--accent-ink'),
            tinted(read('--accent-tint'), [...surfaces.clear, ...surfaces.regular, ...surfaces.thick, ...surfaces.inset], 'tint'),
            4.5,
          );
          check(failures, accentPrefix, '--accent-on', read('--accent-on'), [{ name: '--accent-solid', color: readOpaque('--accent-solid') }], 4.5);
        }
        applySettings({ ...base, appearance, ...flags });

        const onSolid = read('--text-on-solid');
        for (const hue of hues) {
          if (hue === 'yellow') continue;
          check(failures, prefix, `--text-on-solid (${hue})`, onSolid, [{ name: `--solid-${hue}`, color: readOpaque(`--solid-${hue}`) }], 4.5);
        }
        check(
          failures,
          prefix,
          '--ref-black',
          read('--ref-black'),
          [{ name: '--hue-yellow', color: readOpaque('--hue-yellow') }],
          4.5,
        );

        check(failures, prefix, '--field-border', read('--field-border'), materials, 3);
      }
    }
    expect(failures).toEqual([]);
  });
});

describe('saturate', () => {
  const red: Rgba = { r: 255, g: 0, b: 0, a: 1 };

  test('an amount of 1 changes nothing', () => {
    const c = { r: 10, g: 76, b: 88, a: 1 };
    for (const space of ['srgb', 'linear'] as const) {
      const out = saturate(c, 1, space);
      expect(out.r).toBeCloseTo(c.r, 6);
      expect(out.g).toBeCloseTo(c.g, 6);
      expect(out.b).toBeCloseTo(c.b, 6);
    }
  });

  test('an amount of 0 gives the luma gray', () => {
    const out = saturate(red, 0, 'srgb');
    expect(out.r).toBeCloseTo(0.213 * 255, 6);
    expect(out.g).toBeCloseTo(0.213 * 255, 6);
    expect(out.b).toBeCloseTo(0.213 * 255, 6);
  });

  test('1.75 on pure red clamps the other channels to 0 in gamma sRGB', () => {
    const out = saturate(red, 1.75, 'srgb');
    expect(out.r).toBe(255);
    expect(out.g).toBe(0);
    expect(out.b).toBe(0);
  });

  test('1.75 on a dark teal raises its green and blue in gamma sRGB', () => {
    const out = saturate({ r: 10, g: 76, b: 88, a: 1 }, 1.75, 'srgb');
    expect(out.r).toBeCloseTo(0, 6);
    const r = 10 / 255;
    const g = 76 / 255;
    const bl = 88 / 255;
    expect(out.g).toBeCloseTo(255 * ((0.213 - 0.213 * 1.75) * r + (0.715 + 0.285 * 1.75) * g + (0.072 - 0.072 * 1.75) * bl), 6);
  });
});

describe('closestPassing', () => {
  test('finds the lightest gray that passes 4.5 on white', () => {
    const hex = closestPassing('#808080', 'darker', (c) => contrastRatio(c, white) >= 4.5);
    const color = parseColor(`rgb(${Number.parseInt(hex.slice(1, 3), 16)} ${Number.parseInt(hex.slice(3, 5), 16)} ${Number.parseInt(hex.slice(5, 7), 16)})`);
    const ratio = contrastRatio(color, white);
    expect(ratio).toBeGreaterThanOrEqual(4.5);
    expect(ratio).toBeLessThan(4.6);
  });
});
