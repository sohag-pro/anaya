import type { CSSProperties } from 'react';
import { tones, type Tone } from '../../tones';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';

/** The side of the square viewBox. The stylesheet reads it to keep the stroke inside. */
const box = 64;
const centre = box / 2;

export interface ProgressRingProps {
  /** Between 0 and `max`. */
  value: number;
  max?: number;
  /** Names the ring for assistive technology. */
  label: string;
  /** Short text in the centre, such as "62%". Assistive technology reads it as the value. */
  caption?: string;
  /** A plain hue. Wins over `tone`. */
  hue?: SymbolHue;
  /** A state color. Ignored when `hue` is set. */
  tone?: Tone;
}

/** A usage ring. Without a tone or a hue the arc is in the accent. */
export function ProgressRing({ value, max = 1, label, caption, hue, tone }: ProgressRingProps) {
  if (import.meta.env.DEV && tone && hue) console.warn('ProgressRing: both tone and hue set; hue takes precedence');
  const now = max > 0 ? Math.min(Math.max(value, 0), max) : 0;
  const percent = max > 0 ? (now / max) * 100 : 0;

  return (
    <div
      className="a-progress-ring"
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={now}
      aria-valuetext={caption}
      data-tone={hue ? undefined : tone}
      data-hue={hue}
    >
      <svg viewBox={`0 0 ${box} ${box}`} className="a-progress-ring-svg" style={{ '--_box': box } as CSSProperties}>
        <circle className="a-progress-ring-track" cx={centre} cy={centre} fill="none" />
        {/* The radius comes from CSS, so `pathLength` keeps the dash in percent whatever the stroke is. */}
        {percent > 0 && (
          <circle
            className="a-progress-ring-value"
            cx={centre}
            cy={centre}
            fill="none"
            pathLength={100}
            strokeDasharray={`${percent} 100`}
            strokeLinecap="round"
            transform={`rotate(-90 ${centre} ${centre})`}
          />
        )}
      </svg>
      {caption && <span className="a-progress-ring-caption">{caption}</span>}
    </div>
  );
}

/** `color` lists the accent default, the tones, then the hues. */
ProgressRing.options = { color: ['accent', ...tones, ...symbolHues] } as const;
