import { useState, type CSSProperties, type KeyboardEvent } from 'react';

export const barChartTones = ['critical'] as const;
export type BarChartTone = (typeof barChartTones)[number];

export interface BarChartBar {
  /** Unique within the chart, such as the hour. */
  key: string;
  /** `null` means no data: the bar is a short, quiet stub. */
  value: number | null;
  /** Marks a bar that needs attention. */
  tone?: BarChartTone;
  /** Everything about the bar, already formatted, such as "14:00 to 15:00: 1.2 kWh". */
  label: string;
}

export interface BarChartProps {
  /** Names the chart for assistive technology, such as "Energy use by hour, today". */
  label: string;
  /** Oldest first, so the latest bar is on the right. */
  bars: readonly BarChartBar[];
  /** A caption under the left end, such as "00:00". */
  startLabel?: string;
  /** A caption under the middle, such as "12:00". */
  midLabel?: string;
  /** A caption under the right end, such as "Now". */
  endLabel?: string;
}

/**
 * Vertical bars, each as tall as its share of the largest value. Like `DayStrip` it is a labelled list, so
 * screen readers announce how many bars it holds and read each bar's label. It is one tab stop: arrow keys,
 * Home and End move between the bars, and the bar under the pointer or the focus shows its label above the
 * chart. Without either, that line shows the latest bar.
 */
export function BarChart({ label, bars, startLabel, midLabel, endLabel }: BarChartProps) {
  const [active, setActive] = useState<number | null>(null);
  const [focus, setFocus] = useState(Math.max(bars.length - 1, 0));
  const top = Math.max(0, ...bars.map((bar) => bar.value ?? 0));
  const shown = bars[active ?? bars.length - 1];

  const onKeyDown = (event: KeyboardEvent<HTMLOListElement>) => {
    const moves: Record<string, number> = { ArrowLeft: focus - 1, ArrowRight: focus + 1, Home: 0, End: bars.length - 1 };
    const next = moves[event.key];
    if (next === undefined || !bars.length) return;
    event.preventDefault();
    const index = Math.min(Math.max(next, 0), bars.length - 1);
    setFocus(index);
    setActive(index);
    event.currentTarget.querySelectorAll<HTMLElement>('.a-bar-chart-bar')[index]?.focus();
  };

  return (
    <div className="a-bar-chart">
      {/* Each bar reads its own label, so this line is for sighted readers only. */}
      <div className="a-bar-chart-readout" aria-hidden="true">
        {shown?.label}
      </div>
      {/* Time runs left to right in every locale, so the bars keep that direction. */}
      <ol className="a-bar-chart-bars" role="list" aria-label={label} dir="ltr" onKeyDown={onKeyDown} onPointerLeave={() => setActive(null)}>
        {bars.map((bar, index) => (
          <li
            key={bar.key}
            className="a-bar-chart-bar"
            tabIndex={index === focus ? 0 : -1}
            data-tone={bar.value === null ? 'none' : bar.tone}
            data-active={index === active || undefined}
            style={{ '--_value': bar.value === null || top === 0 ? 0 : Math.round((bar.value / top) * 1000) / 1000 } as CSSProperties}
            onPointerEnter={() => setActive(index)}
            onFocus={() => {
              setFocus(index);
              setActive(index);
            }}
            onBlur={() => setActive(null)}
          >
            <span className="a-bar-chart-fill" />
            <span className="a-bar-chart-text">{bar.label}</span>
          </li>
        ))}
      </ol>
      {startLabel || midLabel || endLabel ? (
        // The bars already say when they are, so the captions are for sighted readers only.
        <div className="a-bar-chart-captions" aria-hidden="true">
          <span>{startLabel}</span>
          <span>{midLabel}</span>
          <span>{endLabel}</span>
        </div>
      ) : null}
    </div>
  );
}

BarChart.options = {};
