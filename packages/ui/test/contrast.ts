import type { Rgba } from './css';

function linear(channel: number): number {
  const c = channel / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** WCAG relative luminance. Alpha is ignored: composite first. */
export function luminance(c: Rgba): number {
  return 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
}

/** WCAG contrast ratio between two opaque colors. */
export function contrastRatio(a: Rgba, b: Rgba): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** Source-over of `fg` on an opaque `bg`. The result is opaque. */
export function composite(fg: Rgba, bg: Rgba): Rgba {
  return {
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
  };
}

function encodeChannel(channel: number): number {
  const c = channel <= 0.0031308 ? channel * 12.92 : 1.055 * channel ** (1 / 2.4) - 0.055;
  return c * 255;
}

const clamp = (v: number, min: number, max: number): number => Math.min(max, Math.max(min, v));

/**
 * The Filter Effects `saturate(amount)` matrix applied to an opaque color. Browsers differ on the color
 * space the matrix runs in, so `space` picks gamma-encoded sRGB (`srgb`) or linear light (`linear`).
 */
export function saturate(c: Rgba, amount: number, space: 'srgb' | 'linear'): Rgba {
  const s = amount;
  const m = [
    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
  ];
  const input = space === 'srgb' ? [c.r / 255, c.g / 255, c.b / 255] : [linear(c.r), linear(c.g), linear(c.b)];
  const out = m.map((row) => clamp(row[0]! * input[0]! + row[1]! * input[1]! + row[2]! * input[2]!, 0, 1));
  const [r, g, b] = space === 'srgb' ? out.map((v) => v * 255) : out.map((v) => encodeChannel(v));
  return { r: r!, g: g!, b: b!, a: c.a };
}

function parseHex(hex: string): Rgba {
  const text = hex.replace('#', '');
  const full = text.length === 3 ? [...text].map((ch) => ch + ch).join('') : text;
  return {
    r: Number.parseInt(full.slice(0, 2), 16),
    g: Number.parseInt(full.slice(2, 4), 16),
    b: Number.parseInt(full.slice(4, 6), 16),
    a: 1,
  };
}

function toHex(c: Rgba): string {
  return `#${[c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('').toUpperCase()}`;
}

function toOklch(c: Rgba): { l: number; c: number; h: number } {
  const r = linear(c.r);
  const g = linear(c.g);
  const b = linear(c.b);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { l: lightness, c: Math.hypot(a, bb), h: Math.atan2(bb, a) };
}

/** Returns linear sRGB channels, which may fall outside 0 to 1. */
function fromOklch(l: number, c: number, h: number): [number, number, number] {
  const a = c * Math.cos(h);
  const b = c * Math.sin(h);
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
  ];
}

function encode(channel: number): number {
  const c = channel <= 0.0031308 ? channel * 12.92 : 1.055 * channel ** (1 / 2.4) - 0.055;
  return c * 255;
}

const inGamut = (rgb: readonly number[]): boolean => rgb.every((v) => v >= -0.0005 && v <= 1.0005);

/**
 * The §5.5 seed method: steps OKLCH lightness by 0.001 in `direction`, lowers chroma when a step leaves
 * the sRGB gamut, and returns the first color (as `#RRGGBB`) that passes. Use it when a hue is added or changed.
 */
export function closestPassing(hex: string, direction: 'darker' | 'lighter', passes: (c: Rgba) => boolean): string {
  const start = toOklch(parseHex(hex));
  const sign = direction === 'darker' ? -1 : 1;
  for (let step = 0; step <= 1000; step += 1) {
    const l = start.l + sign * step * 0.001;
    if (l < 0 || l > 1) break;
    let chroma = start.c;
    let rgb = fromOklch(l, chroma, start.h);
    while (!inGamut(rgb) && chroma > 0) {
      chroma = Math.max(0, chroma - 0.001);
      rgb = fromOklch(l, chroma, start.h);
    }
    const candidate: Rgba = {
      r: Math.round(Math.min(255, Math.max(0, encode(Math.min(1, Math.max(0, rgb[0])))))),
      g: Math.round(Math.min(255, Math.max(0, encode(Math.min(1, Math.max(0, rgb[1])))))),
      b: Math.round(Math.min(255, Math.max(0, encode(Math.min(1, Math.max(0, rgb[2])))))),
      a: 1,
    };
    if (passes(candidate)) return toHex(candidate);
  }
  throw new Error(`No ${direction} color near ${hex} passes`);
}
