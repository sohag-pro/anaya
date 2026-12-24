export const logoOptions = {
  size: ['small', 'medium', 'large'],
} as const;

export type LogoSize = (typeof logoOptions.size)[number];

export interface LogoProps {
  size?: LogoSize;
  /** Names the mark for assistive technology. Leave it out when a visible "Anaya" sits next to it. */
  label?: string;
}

/**
 * Peak, the Anaya mark, in one color. It inlines `docs/design/logo/anaya-mark-black.svg` with
 * `currentColor`, so it takes the text color around it (§5.13). Never redraw or restyle it.
 */
export function Logo({ size = 'medium', label }: LogoProps) {
  return (
    <svg
      className="a-logo"
      data-size={size}
      viewBox="15.5 17.5 69 67"
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      focusable="false"
    >
      <path
        d="M22 78 50 24l28 54"
        fill="none"
        stroke="currentColor"
        strokeWidth="13"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="50" cy="63.5" r="7" fill="currentColor" />
    </svg>
  );
}

Logo.options = logoOptions;
