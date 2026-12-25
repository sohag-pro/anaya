import { defineGallery } from '../../gallery';
import { QrCode } from './QrCode';

/** A made-up 7 by 7 pattern in the shape the server sends: currentColor modules on a transparent ground. */
export const sampleQrSvg =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 7 7" shape-rendering="crispEdges">' +
  '<path fill="currentColor" d="M0 0h3v1H0zM4 0h3v3H6V1H4zM0 1h1v2H0zM2 2h3v1H2zM1 4h2v1H1zM4 4h1v3H4zM0 6h3v1H0zM6 5h1v2H6z"/>' +
  '</svg>';

export default [
  defineGallery({
    name: 'QrCode',
    options: QrCode.options,
    onBackdrop: true,
    render: () => <QrCode svg={sampleQrSvg} label="QR code for your authenticator app" />,
  }),
];
