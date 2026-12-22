import { useEffect, useRef, type CSSProperties } from 'react';
import { ProgressBar as AriaProgressBar } from 'react-aria-components';
import { tones, type Tone } from '../../tones';
import { useShellOptional } from '../AppShell/shell-context';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';

export interface ProgressBarProps {
  /** Between 0 and `max`. */
  value: number;
  max?: number;
  /** Names the bar for assistive technology. */
  label: string;
  /** A state color. Ignored when `hue` is set. */
  tone?: Tone;
  /** A plain hue. Wins over `tone`. */
  hue?: SymbolHue;
  /** Announces changes through the shell's live region, throttled per `source`. Silent outside an `AppShell`. */
  live?: { source: string };
}

/** A thin progress track. Without a tone or a hue it fills in the accent. */
export function ProgressBar({ value, max = 1, label, tone, hue, live }: ProgressBarProps) {
  if (import.meta.env.DEV && tone && hue) console.warn('ProgressBar: both tone and hue set; hue takes precedence');
  const share = max > 0 ? Math.min(Math.max(value / max, 0), 1) * 100 : 0;
  // Only the announcement rounds: a rounded paint would show 99.6 % as complete.
  const percent = Math.round(share);
  const announce = useShellOptional()?.live;
  const source = live?.source;
  // The value at mount is not news, so only a later change speaks.
  const spoken = useRef(percent);

  useEffect(() => {
    if (spoken.current === percent) return;
    spoken.current = percent;
    if (source !== undefined) announce?.(`${label}: ${percent}%`, source);
  }, [announce, label, percent, source]);

  return (
    <AriaProgressBar
      className="a-progress-bar"
      aria-label={label}
      value={value}
      maxValue={max}
      data-tone={hue ? undefined : tone}
      data-hue={hue}
    >
      <div className="a-progress-bar-value" style={{ '--_share': `${share}%` } as CSSProperties} />
    </AriaProgressBar>
  );
}

/** `color` lists the accent default, the tones, then the hues. */
ProgressBar.options = { color: ['accent', ...tones, ...symbolHues] } as const;
