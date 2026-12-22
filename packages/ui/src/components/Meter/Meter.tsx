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
  /** Each segment takes its share of the sum of all values. */
  segments: MeterSegment[];
  /** Names the meter for assistive technology. */
  label: string;
}

/** A segmented bar. Assistive technology reads each segment's label and share as the value. */
export function Meter({ segments, label }: MeterProps) {
  if (import.meta.env.DEV && segments.some((segment) => segment.tone && segment.hue)) {
    console.warn('Meter: both tone and hue set on a segment; hue takes precedence');
  }
  const total = segments.reduce((sum, segment) => sum + segment.value, 0);
  const share = (value: number) => (total > 0 ? (value / total) * 100 : 0);

  return (
    <div
      className="a-meter"
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={total}
      aria-valuetext={segments.map((segment) => `${segment.label} ${Math.round(share(segment.value))}%`).join(', ')}
    >
      {segments.map((segment) => (
        <div
          key={segment.label}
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
