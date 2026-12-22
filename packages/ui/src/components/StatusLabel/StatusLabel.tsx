import { tones, type Tone } from '../../tones';
import { Dot } from '../Dot/Dot';
import { symbolHues, type SymbolHue } from '../Symbol/Symbol';
import { Text } from '../Text/Text';

export interface StatusLabelProps {
  /** The state in words, so color is never the only signal. */
  label: string;
  /** A state color. Ignored when `hue` is set. */
  tone?: Tone;
  /** A plain hue. Wins over `tone`. */
  hue?: SymbolHue;
  /** Pulses the dot. */
  live?: boolean;
}

/** A status dot beside its word. Without a tone or a hue the dot is neutral. */
export function StatusLabel({ label, tone, hue, live }: StatusLabelProps) {
  if (import.meta.env.DEV && tone && hue) console.warn('StatusLabel: both tone and hue set; hue takes precedence');
  return (
    <span className="a-status-label" data-tone={hue ? undefined : tone} data-hue={hue}>
      <Dot hue={hue} tone={hue ? undefined : tone} live={live} />
      <Text>{label}</Text>
    </span>
  );
}

/** `color` lists the tones, then the hues. */
StatusLabel.options = { color: [...tones, ...symbolHues], live: ['live', 'still'] } as const;
