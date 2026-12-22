import type { CSSProperties } from 'react';
import type { Tone } from '../../tones';
import type { SymbolHue } from '../Symbol/Symbol';

export interface MeterSegment {
  label: string;
  value: number;
  /** A state color. Ignored when `hue` is set. */
  tone?: Tone;
  /** A plain hue. Wins over `tone`. */
  hue?: SymbolHue;
}

export interface MeterProps {
  /** Each segment takes its share of `max`, or of the sum of all values. Empty segments are left out. */
  segments: MeterSegment[];
  /** What a full bar stands for. The part the segments leave over shows as track. A larger sum wins. */
  max?: number;
  /** Names the meter for assistive technology. */
  label: string;
}

/** A segmented bar. Assistive technology reads each segment's label and share as the value. */
export function Meter({ segments, max, label }: MeterProps) {
  if (import.meta.env.DEV && segments.some((segment) => segment.tone && segment.hue)) {
    console.warn('Meter: both tone and hue set on a segment; hue takes precedence');
  }
  const filled = segments.filter((segment) => segment.value > 0);
  const total = filled.reduce((sum, segment) => sum + segment.value, 0);
  const full = Math.max(max ?? 0, total);
  const share = (value: number) => (full > 0 ? (value / full) * 100 : 0);

  return (
    <div
      className="a-meter"
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={full}
      aria-valuenow={total}
      aria-valuetext={filled.map((segment) => `${segment.label} ${Math.round(share(segment.value))}%`).join(', ')}
    >
      {filled.map((segment, index) => (
        <div
          key={index}
          className="a-meter-segment"
          data-tone={segment.hue ? undefined : segment.tone}
          data-hue={segment.hue}
          style={{ '--_share': `${share(segment.value)}%` } as CSSProperties}
        />
      ))}
    </div>
  );
}

Meter.options = {};
