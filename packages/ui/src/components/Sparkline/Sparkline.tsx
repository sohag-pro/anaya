import { tones, type Tone } from '../../tones';

export interface SparklineProps {
  /** Says what the trend is for assistive technology, such as "Battery, falling over the last hour". */
  label: string;
  /** Oldest first. `null` is a gap: the line breaks there. */
  points: readonly (number | null)[];
  /** A state color. Without it the line is in the chart mark color. */
  tone?: Tone;
}

const round = (n: number) => Math.round(n * 100) / 100;

/** A tiny trend line for a tile or a list row. It is one image named by `label`, with no axes or values. */
export function Sparkline({ label, points, tone }: SparklineProps) {
  const values = points.filter((v): v is number => v !== null);
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const x = (i: number) => (points.length > 1 ? (i / (points.length - 1)) * 100 : 50);
  // A flat line sits in the middle; otherwise the line spans the full height.
  const y = (v: number) => (hi > lo ? (1 - (v - lo) / (hi - lo)) * 100 : 50);

  let d = '';
  let open = false;
  points.forEach((v, i) => {
    if (v === null) {
      open = false;
      return;
    }
    const at = `${round(x(i))},${round(y(v))}`;
    // A lone reading draws as a zero-length segment, which the round cap shows as a dot.
    const alone = points[i - 1] == null && points[i + 1] == null;
    d += open ? `L${at}` : `M${at}${alone ? `L${at}` : ''}`;
    open = true;
  });

  return (
    <svg className="a-sparkline" role="img" aria-label={label} viewBox="0 0 100 100" preserveAspectRatio="none" data-tone={tone}>
      <path className="a-sparkline-line" d={d} />
    </svg>
  );
}

/** `tone` lists the chart-mark default, then the tones. */
Sparkline.options = { tone: ['default', ...tones] } as const;
