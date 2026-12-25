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
  insetClear: Surface[];
  selection: Surface[];
  /** A hovered menu row: the selection fill over thick glass. */
  selectionThick: Surface[];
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
    // Toolbar fields and search sit on clear glass. Only text and field borders live there, so only they check it.
    insetClear: over('--material-inset', 'inset', clear),
    selection: over('--selection-fill', 'selection', clear),
    selectionThick: over('--selection-fill', 'selection-thick', thick),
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
    if (ratio < minimum) failures.push(`${prefix} ${token} on ${surface.name}: ${ratio.toFixed(3)}`);
  }
}

/** Tint composited over each base surface, as a new surface list. */
function tinted(tint: Rgba, bases: Surface[], label: string): Surface[] {
  return bases.map((b) => ({ name: `${label} over ${b.name}`, color: composite(tint, b.color) }));
}

/**
 * The color a hovered button paints over its background, read from --button-hover-layer. Buttons paint no
 * pressed layer, because pressing only scales them, and a pointer press is also a hover.
 */
function readWash(): Rgba {
  const image = resolve('var(--button-hover-layer)', 'background-image');
  const stops = [...image.matchAll(/rgba?\([^)]*\)|color\([^)]*\)/g)].map((match) => match[0]);
  if (stops.length === 0 || stops.some((stop) => stop !== stops[0])) {
    throw new Error(`--button-hover-layer must paint one flat color, got "${image}"`);
  }
  const wash = parseColor(stops[0]!);
  if (wash.a === 0) throw new Error('--button-hover-layer paints a fully transparent color');
  return wash;
}

/** The hover wash composited over each surface, as a new surface list. */
function washed(wash: Rgba, surfaces: Surface[]): Surface[] {
  return surfaces.map((s) => ({ name: `hovered ${s.name}`, color: composite(wash, s.color) }));
}

const hexColor = (hex: string): Rgba => ({
  r: Number.parseInt(hex.slice(1, 3), 16),
  g: Number.parseInt(hex.slice(3, 5), 16),
  b: Number.parseInt(hex.slice(5, 7), 16),
  a: 1,
});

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
        check(failures, prefix, '--text-primary (selection over thick)', read('--text-primary'), s.selectionThick, 4.5);
        check(failures, prefix, '--text-secondary (selection over thick)', read('--text-secondary'), s.selectionThick, 4.5);
        check(failures, prefix, '--tone-critical-ink (selection over thick)', read('--tone-critical-ink'), s.selectionThick, 4.5);
        check(failures, prefix, '--text-primary (inset over clear)', read('--text-primary'), s.insetClear, 4.5);
        check(failures, prefix, '--text-secondary (inset over clear)', read('--text-secondary'), s.insetClear, 4.5);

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
        check(failures, prefix, '--field-border (inset over clear)', read('--field-border'), s.insetClear, 3);
      }
    }
    expect(failures).toEqual([]);
  });

  // A tone mark is a graphic that carries state, such as a day strip bar, so it is a UI part and needs 3:1. The strip sits on
  // a card, a sheet or a list row, never on the bare backdrop or the clear chrome, so those are its surfaces (the
  // same ruling as tinted buttons, R18). The empty day is no state, so its quiet fill has no minimum.
  test('tone marks and day strip bars reach 3:1 on the materials a strip sits on', () => {
    const failures: string[] = [];
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const surfaces = [...s.regular, ...s.thick, ...s.inset];
        for (const tone of ['success', 'warning', 'critical'] as const) {
          check(failures, `${appearance} ${mode}`, `--tone-${tone}-mark`, read(`--tone-${tone}-mark`), surfaces, 3);
          check(failures, `${appearance} ${mode}`, `--day-strip-${tone}`, read(`--day-strip-${tone}`), surfaces, 3);
        }
      }
    }
    expect(failures).toEqual([]);
  });

  // Chart lines and bars are graphics that carry the data, so they are UI parts and need 3:1. Like a day strip, a chart
  // sits on a card, a sheet or a list row. The area under a line, the gridlines, the outage bands and an empty bar only
  // support what the line and the labels already say, so they have no minimum.
  test('chart lines and bars reach 3:1 on the materials a chart sits on', () => {
    const failures: string[] = [];
    const marks = ['--line-chart-line', '--line-chart-threshold', '--bar-chart-bar', '--bar-chart-critical', '--sparkline-line'];
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const surfaces = [...s.regular, ...s.thick, ...s.inset];
        for (const token of marks) check(failures, `${appearance} ${mode}`, token, read(token), surfaces, 3);
        check(failures, `${appearance} ${mode}`, '--line-chart-threshold-label-color', read('--line-chart-threshold-label-color'), surfaces, 4.5);
      }
    }
    expect(failures).toEqual([]);
  });

  // Each button label over the hover wash. Buttons sit on the backdrop, on glass and on inset fills; the selected
  // row is a list state with its own hover fill, so it is no base here. The secondary and glass backgrounds are the
  // inset and clear surfaces. Tinted and secondary buttons sit on glass, never on the backdrop (rulings R18, R25).
  test('button labels pass on every surface when hovered', () => {
    const failures: string[] = [];
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const prefix = `${appearance} ${mode} hovered`;
        applySettings({ ...base, appearance, ...flags });
        const wash = readWash();
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const glass = [...s.clear, ...s.regular, ...s.thick, ...s.inset];
        const onBackdropAndGlass = [...s.backdrop, ...glass];
        const solid = (token: string): Surface[] => [{ name: token, color: readOpaque(token) }];

        // Secondary (glass only) and glass labels, and the critical label on plain and glass buttons (backdrop OK),
        // and secondary critical on glass only
        check(failures, prefix, '--text-primary', read('--text-primary'), washed(wash, [...glass, ...s.insetClear]), 4.5);
        const critical = read('--tone-critical-ink');
        check(failures, prefix, '--tone-critical-ink', critical, washed(wash, onBackdropAndGlass), 4.5);
        check(failures, prefix, '--tone-critical-ink (tint)', critical, washed(wash, tinted(read('--tone-critical-tint'), glass, 'tint')), 4.5);
        check(failures, prefix, '--text-on-solid (critical)', read('--text-on-solid'), washed(wash, solid('--tone-critical-solid')), 4.5);

        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const accentPrefix = `${prefix} accent ${accent}`;
          const ink = read('--accent-ink');
          check(failures, accentPrefix, '--accent-ink', ink, washed(wash, onBackdropAndGlass), 4.5);
          check(failures, accentPrefix, '--accent-ink (tint)', ink, washed(wash, tinted(read('--accent-tint'), glass, 'tint')), 4.5);
          check(failures, accentPrefix, '--accent-on', read('--accent-on'), washed(wash, solid('--accent-solid')), 4.5);
        }
      }
    }
    expect(failures).toEqual([]);
  });
});

describe('gate pins', () => {
  test('field-border reaches 3:1 over clear chrome (inset over clear)', () => {
    // The toolbar renders fields on clear glass, so the border must hold on the inset fill there too.
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const border = read('--field-border');
        expect(s.insetClear.length).toBeGreaterThan(0);
        for (const surface of s.insetClear) {
          const ratio = contrastRatio(composite(border, surface.color), surface.color);
          expect(ratio, `${appearance} ${mode} --field-border on ${surface.name}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
  });

  test('the search field placeholder reaches 4.5:1 on its glass and inset bases', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const placeholder = read('--search-field-placeholder-color');
        for (const surface of [...s.clear, ...s.insetClear, ...s.inset]) {
          const ratio = contrastRatio(composite(placeholder, surface.color), surface.color);
          expect(ratio, `${appearance} ${mode} placeholder on ${surface.name}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    }
  });

  // A form field and an empty checkbox paint the inset fill. It sits on a material, never straight on the backdrop: a card, a sheet,
  // or the opaque group a FormSection draws for itself.
  test('the field and checkbox colors pass on the inset fill over every material a form sits on', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const fill = read('--text-field-bg');
        const group = read('--form-section-bg-standalone');
        const bases = [...s.regular, ...s.thick, ...s.backdrop.map((b) => ({ name: `group/${b.name}`, color: composite(group, b.color) }))];
        const fields = bases.map((b) => ({ name: `field/${b.name}`, color: composite(fill, b.color) }));
        const areaFill = read('--text-area-bg');
        const areas = bases.map((b) => ({ name: `text area/${b.name}`, color: composite(areaFill, b.color) }));
        const numberFill = read('--number-field-bg');
        const numbers = bases.map((b) => ({ name: `number field/${b.name}`, color: composite(numberFill, b.color) }));
        const selectFill = read('--select-bg');
        const selects = bases.map((b) => ({ name: `select/${b.name}`, color: composite(selectFill, b.color) }));
        const steps = [
          ...numbers,
          ...tinted(read('--number-field-step-bg-hover'), numbers, 'hovered step'),
          ...tinted(read('--number-field-step-bg-pressed'), numbers, 'pressed step'),
        ];
        const failures: string[] = [];
        const prefix = `${appearance} ${mode}`;
        check(failures, prefix, '--text-field-color', read('--text-field-color'), fields, 4.5);
        check(failures, prefix, '--text-field-placeholder-color', read('--text-field-placeholder-color'), fields, 4.5);
        check(failures, prefix, '--text-field-border', read('--text-field-border'), fields, 3);
        check(failures, prefix, '--text-field-border-invalid', read('--text-field-border-invalid'), fields, 3);
        check(failures, prefix, '--text-field-error-color', read('--text-field-error-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--text-area-color', read('--text-area-color'), areas, 4.5);
        check(failures, prefix, '--text-area-placeholder-color', read('--text-area-placeholder-color'), areas, 4.5);
        check(failures, prefix, '--text-area-border', read('--text-area-border'), areas, 3);
        check(failures, prefix, '--text-area-border-invalid', read('--text-area-border-invalid'), areas, 3);
        check(failures, prefix, '--text-area-error-color', read('--text-area-error-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--number-field-color', read('--number-field-color'), numbers, 4.5);
        check(failures, prefix, '--number-field-border', read('--number-field-border'), numbers, 3);
        check(failures, prefix, '--number-field-border-invalid', read('--number-field-border-invalid'), numbers, 3);
        check(failures, prefix, '--number-field-error-color', read('--number-field-error-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--number-field-step-color', read('--number-field-step-color'), steps, 3);
        check(failures, prefix, '--select-color', read('--select-color'), selects, 4.5);
        check(failures, prefix, '--select-placeholder-color', read('--select-placeholder-color'), selects, 4.5);
        check(failures, prefix, '--select-border', read('--select-border'), selects, 3);
        check(failures, prefix, '--select-border-invalid', read('--select-border-invalid'), selects, 3);
        check(failures, prefix, '--select-chevron-color', read('--select-chevron-color'), selects, 3);
        check(failures, prefix, '--select-error-color', read('--select-error-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--checkbox-border', read('--checkbox-border'), fields, 3);
        check(failures, prefix, '--checkbox-border-invalid', read('--checkbox-border-invalid'), fields, 3);
        check(failures, prefix, '--checkbox-color', read('--checkbox-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--checkbox-error-color', read('--checkbox-error-color'), [...bases, ...s.backdrop], 4.5);
        expect(failures).toEqual([]);
      }
    }
  });

  // A switch sits straight on the material a form row sits on: a card, a sheet, or a FormSection's own group.
  test('switch tracks, thumbs and text pass on every material a form sits on, in every accent', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const failures: string[] = [];
        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
          const group = read('--form-section-bg-standalone');
          const bases = [...s.regular, ...s.thick, ...s.backdrop.map((b) => ({ name: `group/${b.name}`, color: composite(group, b.color) }))];
          const on = tinted(read('--switch-track-bg-on'), bases, 'on track');
          const prefix = `${appearance} ${mode} accent ${accent}`;
          check(failures, prefix, '--switch-track-border', read('--switch-track-border'), bases, 3);
          check(failures, prefix, '--switch-track-border-invalid', read('--switch-track-border-invalid'), bases, 3);
          // The on state shows by the track against the surface, or, where an accent's fill is too light for
          // that (Yellow on light glass), by its dark thumb against the surface.
          const trackOn = read('--switch-track-bg-on');
          const thumbOn = read('--switch-thumb-bg-on');
          for (const surface of bases) {
            const track = contrastRatio(composite(trackOn, surface.color), surface.color);
            const thumb = contrastRatio(composite(thumbOn, surface.color), surface.color);
            if (track < 3 && thumb < 3) failures.push(`${prefix} --switch-track-bg-on and --switch-thumb-bg-on on ${surface.name}: ${track.toFixed(3)}, ${thumb.toFixed(3)}`);
          }
          check(failures, prefix, '--switch-thumb-bg-on', read('--switch-thumb-bg-on'), on, 3);
          check(failures, prefix, '--switch-color', read('--switch-color'), bases, 4.5);
          check(failures, prefix, '--switch-description-color', read('--switch-description-color'), bases, 4.5);
          check(failures, prefix, '--switch-error-color', read('--switch-error-color'), bases, 4.5);
        }
        expect(failures).toEqual([]);
      }
    }
  });

  // A segmented control sits on a card or a sheet, like a form field. Its track is a fill, and the selected
  // segment is the selection fill over that track. On clear chrome glass the accent label would drop below 4.5:1
  // in dark, so the control does not go in the toolbar.
  test('segmented control labels pass on the track and on the selected pill, in every accent', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const failures: string[] = [];
        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
          const track = tinted(read('--segmented-control-bg'), [...s.regular, ...s.thick], 'track');
          const hovered = tinted(read('--segmented-control-segment-bg-hover'), track, 'hovered');
          const selected = tinted(read('--segmented-control-selected-bg'), track, 'selected');
          const prefix = `${appearance} ${mode} accent ${accent}`;
          check(failures, prefix, '--segmented-control-segment-color', read('--segmented-control-segment-color'), [...track, ...hovered], 4.5);
          check(failures, prefix, '--segmented-control-selected-color', read('--segmented-control-selected-color'), selected, 4.5);
          check(failures, prefix, '--segmented-control-label-color', read('--segmented-control-label-color'), [...s.regular, ...s.thick], 4.5);
        }
        expect(failures).toEqual([]);
      }
    }
  });

  // A month grid sits on a card or a sheet. A day's number sits on that material or under the hover fill; today rings
  // its number in the accent ink, a UI part, and the selected day is the accent solid. The tone dots carry state, so
  // they are UI parts too. Days of the months around are disabled and take no focus, so their muted number has no minimum.
  test('month grid days, rings and marks pass on the card and the sheet, in every accent', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const failures: string[] = [];
        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
          const materials = [...s.regular, ...s.thick];
          const days = [...materials, ...tinted(read('--month-grid-cell-bg-hover'), materials, 'hover')];
          const prefix = `${appearance} ${mode} accent ${accent}`;
          check(failures, prefix, '--month-grid-heading-color', read('--month-grid-heading-color'), materials, 4.5);
          check(failures, prefix, '--month-grid-weekday-color', read('--month-grid-weekday-color'), materials, 4.5);
          check(failures, prefix, '--month-grid-day-color', read('--month-grid-day-color'), days, 4.5);
          check(failures, prefix, '--month-grid-today-color', read('--month-grid-today-color'), days, 4.5);
          check(failures, prefix, '--month-grid-today-ring-color', read('--month-grid-today-ring-color'), days, 3);
          check(failures, prefix, '--month-grid-selected-color', read('--month-grid-selected-color'), [{ name: 'selected-bg', color: readOpaque('--month-grid-selected-bg') }], 4.5);
          for (const tone of ['neutral', 'info', 'success', 'warning', 'critical'] as const) {
            check(failures, prefix, `--month-grid-mark-${tone}`, read(`--month-grid-mark-${tone}`), days, 3);
          }
        }
        expect(failures).toEqual([]);
      }
    }
  });

  // A select's list is a menu: rows on thick glass, with the hover fill under the focused row.
  test('select list rows pass on thick glass and under the hover fill, in every accent', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const failures: string[] = [];
        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
          const rows = [...s.thick, ...tinted(read('--select-item-bg-hover'), s.thick, 'hovered')];
          const prefix = `${appearance} ${mode} accent ${accent}`;
          check(failures, prefix, '--select-item-color', read('--select-item-color'), rows, 4.5);
          check(failures, prefix, '--select-item-description-color', read('--select-item-description-color'), rows, 4.5);
          check(failures, prefix, '--select-item-check-color', read('--select-item-check-color'), rows, 3);
        }
        expect(failures).toEqual([]);
      }
    }
  });

  // A date and time field paints the same inset fill as a text field. Its calendar opens on thick glass, where a
  // hovered day or arrow adds the hover fill and the selected day is the accent solid.
  test('the date and time field and its calendar pass on their fills', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        applySettings({ ...base, appearance, ...flags });
        const s = buildSurfaces(mode === 'default' ? readSaturation() : null);
        const fill = read('--date-time-field-bg');
        const group = read('--form-section-bg-standalone');
        const bases = [...s.regular, ...s.thick, ...s.backdrop.map((b) => ({ name: `group/${b.name}`, color: composite(group, b.color) }))];
        const fields = bases.map((b) => ({ name: `field/${b.name}`, color: composite(fill, b.color) }));
        const hover = read('--date-time-field-button-bg-hover');
        const hoveredFields = tinted(hover, fields, 'hover');
        const calendar = [...s.thick, ...tinted(read('--date-time-field-calendar-cell-bg-hover'), s.thick, 'hover')];
        const failures: string[] = [];
        const prefix = `${appearance} ${mode}`;
        check(failures, prefix, '--date-time-field-color', read('--date-time-field-color'), fields, 4.5);
        check(failures, prefix, '--date-time-field-placeholder-color', read('--date-time-field-placeholder-color'), fields, 4.5);
        check(failures, prefix, '--date-time-field-border', read('--date-time-field-border'), fields, 3);
        check(failures, prefix, '--date-time-field-border-invalid', read('--date-time-field-border-invalid'), fields, 3);
        check(failures, prefix, '--date-time-field-button-color', read('--date-time-field-button-color'), [...fields, ...hoveredFields], 3);
        check(failures, prefix, '--date-time-field-error-color', read('--date-time-field-error-color'), [...bases, ...s.backdrop], 4.5);
        check(failures, prefix, '--date-time-field-segment-color-focus', read('--date-time-field-segment-color-focus'), [{ name: 'segment-bg-focus', color: readOpaque('--date-time-field-segment-bg-focus') }], 4.5);
        check(failures, prefix, '--date-time-field-calendar-heading-color', read('--date-time-field-calendar-heading-color'), s.thick, 4.5);
        check(failures, prefix, '--date-time-field-calendar-weekday-color', read('--date-time-field-calendar-weekday-color'), s.thick, 4.5);
        check(failures, prefix, '--date-time-field-calendar-cell-color', read('--date-time-field-calendar-cell-color'), calendar, 4.5);
        check(failures, prefix, '--date-time-field-calendar-cell-color-today', read('--date-time-field-calendar-cell-color-today'), calendar, 4.5);
        check(failures, prefix, '--date-time-field-calendar-nav-color', read('--date-time-field-calendar-nav-color'), calendar, 3);
        check(failures, prefix, '--date-time-field-calendar-cell-color-selected', read('--date-time-field-calendar-cell-color-selected'), [{ name: 'cell-bg-selected', color: readOpaque('--date-time-field-calendar-cell-bg-selected') }], 4.5);
        expect(failures).toEqual([]);
      }
    }
  });

  // A banner is a tone tint on the solid surface, so only the backdrop behind that surface varies.
  test('banner text, glyphs and actions pass on every tone tint', () => {
    for (const appearance of ['light', 'dark'] as const) {
      for (const [mode, flags] of Object.entries(modes)) {
        const failures: string[] = [];
        for (const accent of accents) {
          applySettings({ ...base, appearance, accent, ...flags });
          const solid = read('--surface-solid-bg');
          const surfaces = buildSurfaces(null).backdrop.map((b) => ({ name: `solid/${b.name}`, color: composite(solid, b.color) }));
          for (const tone of ['info', 'success', 'warning', 'critical'] as const) {
            const banner = tinted(read(`--banner-bg-${tone}`), surfaces, `banner ${tone}`);
            const prefix = `${appearance} ${mode} accent ${accent}`;
            check(failures, prefix, '--banner-color', read('--banner-color'), banner, 4.5);
            check(failures, prefix, `--banner-ink-${tone}`, read(`--banner-ink-${tone}`), banner, 3);
            // A plain button or a link in the action slot, hovered or not.
            check(failures, prefix, '--accent-ink', read('--accent-ink'), [...banner, ...washed(readWash(), banner)], 4.5);
          }
        }
        expect(failures).toEqual([]);
      }
    }
  });

  test('the inset surface list includes inset over clear', () => {
    applySettings({ ...base, appearance: 'light' });
    const s = buildSurfaces(null);
    expect(s.insetClear.length).toBeGreaterThan(0);
    expect(s.insetClear.every((surface) => surface.name.startsWith('inset/clear/'))).toBe(true);
  });

  test('failure messages carry three decimals', () => {
    // Find a color whose ratio on white rounds to 4.50 at two decimals but sits below 4.5.
    let crafted: Rgba | undefined;
    for (let r = 100; r < 140 && !crafted; r += 1) {
      for (let g = 100; g < 140 && !crafted; g += 1) {
        const candidate: Rgba = { r, g, b: 118, a: 1 };
        const ratio = contrastRatio(candidate, white);
        if (ratio >= 4.495 && ratio < 4.5) crafted = candidate;
      }
    }
    expect(crafted, 'a color just under 4.5 on white').toBeDefined();
    const failures: string[] = [];
    check(failures, 'crafted', '--token', crafted!, [{ name: 'white', color: white }], 4.5);
    expect(failures).toHaveLength(1);
    expect(failures[0]).toMatch(/: 4\.49\d$/);
    expect(failures[0]).not.toMatch(/: 4\.50$/);
  });
});

describe('saturate', () => {
  test('1.75 in linear light differs from the input and from gamma sRGB', () => {
    const c = { r: 10, g: 76, b: 88, a: 1 };
    const linearOut = saturate(c, 1.75, 'linear');
    const srgbOut = saturate(c, 1.75, 'srgb');
    expect(Math.abs(linearOut.g - c.g)).toBeGreaterThan(1);
    expect(Math.abs(linearOut.g - srgbOut.g)).toBeGreaterThan(1);
  });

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

  test('moves lighter until a gray passes 4.5 on black', () => {
    const black: Rgba = { r: 0, g: 0, b: 0, a: 1 };
    const hex = closestPassing('#101010', 'lighter', (c) => contrastRatio(c, black) >= 4.5);
    const ratio = contrastRatio(hexColor(hex), black);
    expect(ratio).toBeGreaterThanOrEqual(4.5);
    expect(ratio).toBeLessThan(4.6);
  });
});
