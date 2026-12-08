import { describe, expect, test } from 'vitest';
import { composite, closestPassing, contrastRatio } from './contrast';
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

function read(token: string): Rgba {
  return parseColor(resolve(`var(${token})`, 'background-color'));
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

function buildSurfaces(): Surfaces {
  const backdrop = backdrops.map((n) => ({ name: `backdrop-${n}`, color: read(`--backdrop-${n === 'base' ? 'base' : n}`) }));
  const over = (token: string, label: string, bases: Surface[]): Surface[] =>
    bases.map((b) => ({ name: `${label}/${b.name}`, color: composite(read(token), b.color) }));
  const clear = over('--material-clear', 'clear', backdrop);
  const regular = over('--material-regular', 'regular', backdrop);
  const thick = over('--material-thick', 'thick', backdrop);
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
        const s = buildSurfaces();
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
          const surfaces = buildSurfaces();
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
          check(failures, accentPrefix, '--accent-on', read('--accent-on'), [{ name: '--accent-solid', color: read('--accent-solid') }], 4.5);
        }
        applySettings({ ...base, appearance, ...flags });

        const onSolid = read('--text-on-solid');
        for (const hue of hues) {
          if (hue === 'yellow') continue;
          check(failures, prefix, `--text-on-solid (${hue})`, onSolid, [{ name: `--solid-${hue}`, color: read(`--solid-${hue}`) }], 4.5);
        }
        check(
          failures,
          prefix,
          '--ref-black',
          read('--ref-black'),
          [{ name: '--hue-yellow', color: read('--hue-yellow') }],
          4.5,
        );

        check(failures, prefix, '--field-border', read('--field-border'), materials, 3);
      }
    }
    expect(failures).toEqual([]);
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
