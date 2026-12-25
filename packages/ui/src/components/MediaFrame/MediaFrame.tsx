export const mediaFrameKinds = ['image', 'video', 'pdf'] as const;
export type MediaFrameKind = (typeof mediaFrameKinds)[number];

export interface MediaFrameProps {
  kind: MediaFrameKind;
  src: string;
  /** What the image shows. Required when `kind` is `image`. */
  alt?: string;
  /** Names the video player or the PDF frame. */
  title?: string;
}

/** A preview: an image scaled to fit, a video player with the browser's controls, or a PDF in a frame. */
export function MediaFrame({ kind, src, alt, title }: MediaFrameProps) {
  if (import.meta.env.DEV && kind === 'image' && alt === undefined) {
    console.warn('MediaFrame: an image needs alt text. Pass alt="" only when the image is decorative.');
  }
  return (
    <div className="a-media-frame" data-kind={kind}>
      {kind === 'image' ? (
        <img className="a-media-frame-media" data-kind="image" src={src} alt={alt ?? ''} decoding="async" />
      ) : kind === 'video' ? (
        // The source is the person's own upload, which has no caption track.
        // oxlint-disable-next-line jsx-a11y/media-has-caption
        <video className="a-media-frame-media" data-kind="video" src={src} controls preload="metadata" aria-label={title} />
      ) : (
        <iframe className="a-media-frame-media" data-kind="pdf" src={src} title={title ?? 'Document preview'} />
      )}
    </div>
  );
}

MediaFrame.options = { kind: mediaFrameKinds };
