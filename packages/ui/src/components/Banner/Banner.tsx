import type { ReactNode } from 'react';
import { Icon } from '../../icons/Icon';
import type { IconName } from '../../icons/names';
import type { Tone } from '../../tones';
import { surfaceRoot } from '../Surface/surface-root';

export const bannerTones = ['info', 'success', 'warning', 'critical'] as const satisfies readonly Tone[];
export type BannerTone = (typeof bannerTones)[number];

export interface BannerProps {
  tone?: BannerTone;
  title?: string;
  /** The message. */
  children: ReactNode;
  /** One control, such as a `plain` button or a link. */
  action?: ReactNode;
}

/** The glyph and its spoken name, so the tone never rests on color. */
const marks: Record<BannerTone, { icon: IconName; name: string }> = {
  info: { icon: 'info', name: 'Information' },
  success: { icon: 'check-circle', name: 'Success' },
  warning: { icon: 'warning', name: 'Warning' },
  critical: { icon: 'error', name: 'Error' },
};

/** An inline message about the page or the form it sits in. Warnings and errors are announced at once. */
export function Banner({ tone = 'info', title, children, action }: BannerProps) {
  const { icon, name } = marks[tone];
  return (
    <div
      {...surfaceRoot('solid', 'a-banner')}
      data-tone={tone}
      role={tone === 'warning' || tone === 'critical' ? 'alert' : 'status'}
    >
      <div className="a-banner-content">
        <Icon name={icon} label={name} />
        <div className="a-banner-main">
          <div className="a-banner-body">
            {title ? <p className="a-banner-title">{title}</p> : null}
            <div>{children}</div>
          </div>
          {action ? <div className="a-banner-action">{action}</div> : null}
        </div>
      </div>
    </div>
  );
}

Banner.options = { tone: bannerTones } as const;
