import type { ReactNode } from 'react';
import { Link as AriaLink } from 'react-aria-components';
import { surfaceRoot } from '../Surface/surface-root';

export interface MediaCardProps {
  /** Where the card goes. The app's `RouterProvider` handles the navigation. */
  href: string;
  /** Names the link. Clamped to two lines. */
  title: string;
  subtitle?: ReactNode;
  /** A footnote line under the subtitle, such as the date and the size. */
  meta?: ReactNode;
  /** Cover-cropped to the card's aspect ratio. */
  image?: { src: string; alt: string };
  /** Shown on the quiet panel when there is no image. Usually a `Symbol`. Wins over `excerpt`. */
  symbol?: ReactNode;
  /** A `StatusLabel` or a `Badge`, in the top corner. */
  status?: ReactNode;
  /** The start of the text, clamped to a few lines, when there is no image and no symbol. */
  excerpt?: string;
  /** Draws layered edges under the card, so a group of items reads as a stack. */
  stacked?: boolean;
}

/**
 * A gallery card that is one link: an image or a quiet panel on top, then the title, subtitle and meta. The text
 * comes first in the source, so the link's name starts with the title; the stylesheet draws the top above it.
 */
export function MediaCard({ href, title, subtitle, meta, image, symbol, status, excerpt, stacked }: MediaCardProps) {
  let top: ReactNode = null;
  if (image) top = <img className="a-media-card-image" src={image.src} alt={image.alt} loading="lazy" decoding="async" />;
  else if (symbol) top = <span aria-hidden="true">{symbol}</span>;
  else if (excerpt) top = <span className="a-media-card-excerpt" aria-hidden="true">{excerpt}</span>;

  return (
    <div className="a-media-card" data-stacked={stacked || undefined}>
      {stacked ? (
        <>
          <span className="a-media-card-layer" data-depth="2" aria-hidden="true" />
          <span className="a-media-card-layer" data-depth="1" aria-hidden="true" />
        </>
      ) : null}
      <AriaLink
        {...surfaceRoot('solid', 'a-media-card-link')}
        href={href}
      >
        <span className="a-media-card-body">
          <span className="a-media-card-title">
            {title}
          </span>
          {subtitle ? (
            <span className="a-media-card-subtitle">
              {subtitle}
            </span>
          ) : null}
          {meta ? (
            <span className="a-media-card-meta">
              {meta}
            </span>
          ) : null}
        </span>
        <span className="a-media-card-media" data-fill={image ? 'image' : 'panel'}>
          {top}
          {status ? (
            <span className="a-media-card-status">
              {status}
            </span>
          ) : null}
        </span>
      </AriaLink>
    </div>
  );
}

MediaCard.options = { stacked: ['single', 'stacked'] } as const;
