export interface QrCodeProps {
  /** SVG markup from the server, drawn in `currentColor` on a transparent ground. */
  svg: string;
  /** What the code holds, for assistive technology, such as "QR code for your authenticator app". */
  label: string;
}

/**
 * A QR code on a light tile in every appearance, because many scanners can't read light-on-dark codes.
 * The markup comes from the app's own server, never from user input.
 */
export function QrCode({ svg, label }: QrCodeProps) {
  // oxlint-disable-next-line react/no-danger -- the server renders the code; it carries no user input
  return <div className="a-qr-code" role="img" aria-label={label} dangerouslySetInnerHTML={{ __html: svg }} />;
}

QrCode.options = {};
