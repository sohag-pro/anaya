import { useId, useMemo, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from 'react';

export interface LineChartPoint {
  /** When, in epoch milliseconds. Points are oldest first. */
  t: number;
  /** The reading. `null` is a gap: the line breaks there. */
  v: number | null;
}

export interface LineChartThreshold {
  value: number;
  /** Drawn beside the line, such as "High 250 V". */
  label: string;
}

export interface LineChartRange {
  /** Start, in epoch milliseconds. */
  from: number;
  /** End, in epoch milliseconds. */
  to: number;
  /** Such as "Outage". Read out when the pointer is inside the range. */
  label: string;
}

export interface LineChartProps {
  /** Names the chart for assistive technology, such as "Mains voltage, last 24 hours". */
  label: string;
  points: readonly LineChartPoint[];
  /** The unit after each value, such as "V". */
  unit: string;
  /** The bottom of the value axis. Without it the chart pads below the lowest reading or threshold. */
  min?: number;
  /** The top of the value axis. Without it the chart pads above the highest reading or threshold. */
  max?: number;
  /** Dashed lines in the warning tone, each with its label. */
  thresholds?: readonly LineChartThreshold[];
  /** Bands in the critical tone across the full height, such as outages. A very short range keeps a visible width. */
  ranges?: readonly LineChartRange[];
  formatTime?: (t: number) => string;
  formatValue?: (v: number) => string;
  /** A caption under the left end, such as "24 hours ago". */
  startLabel?: string;
  /** A caption under the right end, such as "Now". */
  endLabel?: string;
}

const timeFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
const valueFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const defaultTime = (t: number) => timeFormat.format(t);
const defaultValue = (v: number) => valueFormat.format(v);

/** Gridlines, in percent of the plot height from the top. */
const grid = [25, 50, 75, 100];

const round = (n: number) => Math.round(n * 100) / 100;
const vars = (values: Record<string, number>) =>
  Object.fromEntries(Object.entries(values).map(([key, value]) => [`--_${key}`, round(value)])) as CSSProperties;

/** The index of the point whose time is nearest to `t`. Points are sorted by time. */
function nearest(points: readonly LineChartPoint[], t: number): number {
  let lo = 0;
  let hi = points.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (points[mid]!.t < t) lo = mid + 1;
    else hi = mid;
  }
  if (lo > 0 && t - points[lo - 1]!.t <= points[lo]!.t - t) return lo - 1;
  return lo;
}

/**
 * A time series: a line with a soft area under it, a dot on the latest reading, dashed thresholds and shaded
 * ranges. The plot is one slider for assistive technology: arrow keys step through the readings and announce
 * each one, and a hidden summary gives the lowest, highest and latest readings, so a screen reader never meets
 * hundreds of nodes. Pointer and touch show a crosshair and the same readout.
 */
export function LineChart({
  label,
  points,
  unit,
  min,
  max,
  thresholds = [],
  ranges = [],
  formatTime = defaultTime,
  formatValue = defaultValue,
  startLabel,
  endLabel,
}: LineChartProps) {
  const summaryId = useId();
  const [active, setActive] = useState<number | null>(null);

  const chart = useMemo(() => {
    const readings = points.filter((p): p is { t: number; v: number } => p.v !== null);
    const values = readings.map((p) => p.v);
    const bounds = [...values, ...thresholds.map((th) => th.value)];
    let lo = min ?? (bounds.length ? Math.min(...bounds) : 0);
    let hi = max ?? (bounds.length ? Math.max(...bounds) : 1);
    const pad = (hi - lo) * 0.1 || Math.abs(hi) * 0.1 || 1;
    if (min === undefined) lo -= pad;
    if (max === undefined) hi += pad;
    const t0 = points[0]?.t ?? 0;
    const span = (points.at(-1)?.t ?? 0) - t0;
    const x = (t: number) => (span > 0 ? ((t - t0) / span) * 100 : 50);
    const y = (v: number) => (hi > lo ? (1 - (v - lo) / (hi - lo)) * 100 : 50);

    // Each run of readings between gaps is its own stretch of line and area.
    const runs: { t: number; v: number }[][] = [];
    let run: { t: number; v: number }[] = [];
    for (const p of points) {
      if (p.v === null) {
        if (run.length) runs.push(run);
        run = [];
      } else run.push({ t: p.t, v: p.v });
    }
    if (run.length) runs.push(run);
    const at = (p: { t: number; v: number }) => `${round(x(p.t))},${round(y(p.v))}`;
    // A lone reading draws as a zero-length segment, which the round cap shows as a dot.
    const line = runs.map((r) => `M${r.map(at).join('L')}${r.length === 1 ? `L${at(r[0]!)}` : ''}`).join('');
    const area = runs
      .filter((r) => r.length > 1)
      .map((r) => `M${round(x(r[0]!.t))},100L${r.map(at).join('L')}L${round(x(r.at(-1)!.t))},100Z`)
      .join('');

    const end = t0 + span;
    const bands = ranges
      .filter((r) => r.to >= t0 && r.from <= end)
      .map((r) => {
        const from = x(Math.max(r.from, t0));
        return { range: r, from, span: x(Math.min(r.to, end)) - from };
      });
    const lines = thresholds.filter((th) => th.value >= lo && th.value <= hi).map((th) => ({ threshold: th, y: y(th.value) }));

    let latest = -1;
    for (let i = points.length - 1; i >= 0; i--) {
      if (points[i]!.v !== null) {
        latest = i;
        break;
      }
    }
    return { readings, values, x, y, line, area, bands, lines, latest };
  }, [points, thresholds, ranges, min, max]);

  const describe = (index: number) => {
    const point = points[index];
    if (!point) return 'No data';
    const value = point.v === null ? 'No data' : `${formatValue(point.v)} ${unit}`;
    const range = ranges.find((r) => point.t >= r.from && point.t <= r.to);
    return [formatTime(point.t), value, range?.label].filter(Boolean).join(' · ');
  };

  const shown = active ?? (chart.latest >= 0 ? chart.latest : points.length - 1);
  const readout = describe(shown);
  const point = points[active ?? -1];
  const last = points[chart.latest];

  const summary = (() => {
    if (!chart.values.length) return `${label}. No readings.`;
    const v = (n: number) => `${formatValue(n)} ${unit}`;
    const parts = [
      `${label}. ${chart.readings.length} readings from ${formatTime(points[0]!.t)} to ${formatTime(points.at(-1)!.t)}.`,
      `Lowest ${v(Math.min(...chart.values))}, highest ${v(Math.max(...chart.values))}, latest ${v(last!.v!)}.`,
    ];
    if (thresholds.length) parts.push(`Thresholds: ${thresholds.map((th) => th.label).join(', ')}.`);
    if (ranges.length) {
      const list = ranges.map((r) => `${r.label} from ${formatTime(r.from)} to ${formatTime(r.to)}`).join('; ');
      parts.push(`${ranges.length} ${ranges.length === 1 ? 'range' : 'ranges'}: ${list}.`);
    }
    return parts.join(' ');
  })();

  const onPointer = (event: PointerEvent<HTMLDivElement>) => {
    if (!points.length) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const fraction = rect.width > 0 ? Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1) : 0;
    const t0 = points[0]!.t;
    setActive(nearest(points, t0 + fraction * (points.at(-1)!.t - t0)));
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!points.length) return;
    const page = Math.max(1, Math.round(points.length / 10));
    const moves: Record<string, number> = {
      ArrowLeft: shown - 1,
      ArrowDown: shown - 1,
      ArrowRight: shown + 1,
      ArrowUp: shown + 1,
      PageDown: shown - page,
      PageUp: shown + page,
      Home: 0,
      End: points.length - 1,
    };
    const next = moves[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setActive(Math.min(Math.max(next, 0), points.length - 1));
  };

  return (
    <div className="a-line-chart">
      {/* The slider announces the same text, so the visible readout is for sighted readers only. */}
      <div className="a-line-chart-readout" aria-hidden="true">
        {readout}
      </div>
      {/* Time runs left to right in every locale, so the plot keeps that direction. */}
      <div
        className="a-line-chart-plot"
        dir="ltr"
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-describedby={summaryId}
        aria-valuemin={0}
        aria-valuemax={Math.max(points.length - 1, 0)}
        aria-valuenow={shown}
        aria-valuetext={readout}
        data-active={active !== null || undefined}
        onPointerMove={onPointer}
        onPointerDown={onPointer}
        onPointerLeave={() => setActive(null)}
        onBlur={() => setActive(null)}
        onKeyDown={onKeyDown}
      >
        {chart.bands.map(({ range, from, span }) => (
          <span key={`${range.from}-${range.to}`} className="a-line-chart-range" style={vars({ from, span })} />
        ))}
        <svg className="a-line-chart-svg" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
          {grid.map((y) => (
            <line key={y} className="a-line-chart-grid" x1={0} x2={100} y1={y} y2={y} />
          ))}
          <path className="a-line-chart-area" d={chart.area} />
          <path className="a-line-chart-line" d={chart.line} />
          {chart.lines.map(({ threshold, y }) => (
            <line key={threshold.value} className="a-line-chart-threshold" x1={0} x2={100} y1={round(y)} y2={round(y)} />
          ))}
        </svg>
        {chart.lines.map(({ threshold, y }) => (
          <span key={threshold.value} className="a-line-chart-threshold-label" style={vars({ y })} aria-hidden="true">
            {threshold.label}
          </span>
        ))}
        {last && last.v !== null ? (
          <span className="a-line-chart-dot" style={vars({ x: chart.x(last.t), y: chart.y(last.v) })} />
        ) : null}
        <span className="a-line-chart-crosshair" style={vars({ x: point ? chart.x(point.t) : 0 })} />
        {point && point.v !== null ? (
          <span className="a-line-chart-point" style={vars({ x: chart.x(point.t), y: chart.y(point.v) })} />
        ) : null}
      </div>
      {startLabel || endLabel ? (
        <div className="a-line-chart-captions" aria-hidden="true">
          <span>{startLabel}</span>
          <span>{endLabel}</span>
        </div>
      ) : null}
      <span id={summaryId} className="a-line-chart-summary">
        {summary}
      </span>
    </div>
  );
}

LineChart.options = {};
