import { afterEach, expect, test } from 'vitest';
import { render } from 'vitest-browser-react';
import { expectNoAxeViolations } from '../../../test/a11y';
import { applySettings } from '../../settings';
import { sampleQrSvg } from './QrCode.gallery';
import { QrCode } from './QrCode';

const appearance = (value: 'light' | 'dark') =>
  applySettings({ appearance: value, accent: 'blue', textSize: 'default', reduceTransparency: false, increaseContrast: false, reduceMotion: false });

function find(selector: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

afterEach(() => appearance('light'));

test('the code is 192 pixels square inside a 12 pixel light margin', async () => {
  await render(<QrCode svg={sampleQrSvg} label="QR code" />);
  const box = find('.a-qr-code').getBoundingClientRect();
  expect(box.width).toBe(216);
  expect(box.height).toBe(216);
  expect(find('.a-qr-code svg').getBoundingClientRect().width).toBe(192);
});

test('the code stays dark on light in dark appearance', async () => {
  appearance('dark');
  await render(<QrCode svg={sampleQrSvg} label="QR code" />);
  const style = getComputedStyle(find('.a-qr-code'));
  expect(style.backgroundColor).toBe('rgb(255, 255, 255)');
  expect(style.color).toBe('rgb(0, 0, 0)');
});

test('the code is one named image', async () => {
  const view = await render(<QrCode svg={sampleQrSvg} label="QR code for your authenticator app" />);
  const code = find('.a-qr-code');
  expect(code.getAttribute('role')).toBe('img');
  expect(code.getAttribute('aria-label')).toBe('QR code for your authenticator app');
  await expectNoAxeViolations(view.container);
});
