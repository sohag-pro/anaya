import { expect, test, vi } from 'vitest';
import { page } from 'vitest/browser';
import { render } from 'vitest-browser-react';
import desk from '../../../gallery/assets/desk.svg?url';
import { expectNoAxeViolations } from '../../../test/a11y';
import { MediaFrame } from './MediaFrame';

function find<T extends HTMLElement = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`No element for ${selector}`);
  return el;
}

const root = () => getComputedStyle(document.documentElement);

test('an image is scaled to fit, rounded, with its alt text and a height cap from the token', async () => {
  await page.viewport(1280, 800);
  const view = await render(<MediaFrame kind="image" src={desk} alt="A desk with a plant" />);
  await expect.element(view.getByRole('img', { name: 'A desk with a plant' })).toBeInTheDocument();
  const img = find<HTMLImageElement>('img.a-media-frame-media');
  await vi.waitFor(() => expect(img.complete && img.naturalWidth > 0).toBe(true));
  const style = getComputedStyle(img);
  expect(style.objectFit).toBe('contain');
  expect(Number.parseFloat(style.borderTopLeftRadius)).toBe(Number.parseFloat(root().getPropertyValue('--ref-radius-18')));
  expect(style.maxHeight).toBe(`${800 * 0.7}px`);
  expect(img.getBoundingClientRect().height).toBeLessThanOrEqual(800 * 0.7 + 0.5);
  expect(img.getBoundingClientRect().width).toBeLessThanOrEqual(find('.a-media-frame').getBoundingClientRect().width + 0.5);
});

test('an image without alt warns in development and renders as decorative', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  await render(<MediaFrame kind="image" src={desk} />);
  expect(warn).toHaveBeenCalledWith(expect.stringContaining('alt'));
  expect(find('img').getAttribute('alt')).toBe('');
  warn.mockRestore();
});

test('a video gets the browser controls, loads only its metadata and is named by the title', async () => {
  const view = await render(<MediaFrame kind="video" src="about:blank" title="Garden walk" />);
  const video = find<HTMLVideoElement>('video.a-media-frame-media');
  expect(video.controls).toBe(true);
  expect(video.preload).toBe('metadata');
  expect(video.getAttribute('aria-label')).toBe('Garden walk');
  expect(getComputedStyle(video).width).toBe(getComputedStyle(find('.a-media-frame')).width);
  await expectNoAxeViolations(view.container);
});

test('a PDF opens in a full-width frame of the token height, titled for screen readers', async () => {
  await page.viewport(1280, 800);
  const view = await render(<MediaFrame kind="pdf" src="about:blank" title="Bike repair manual" />);
  const frame = find<HTMLIFrameElement>('iframe.a-media-frame-media');
  expect(frame.title).toBe('Bike repair manual');
  expect(frame.getBoundingClientRect().height).toBeCloseTo(800 * 0.75, 0);
  expect(getComputedStyle(frame).borderTopWidth).toBe('0px');
  await expectNoAxeViolations(view.container);
});

test('a PDF without a title still has a name', async () => {
  await render(<MediaFrame kind="pdf" src="about:blank" />);
  expect(find<HTMLIFrameElement>('iframe').title).toBe('Document preview');
});

test('axe finds no violations for an image', async () => {
  const view = await render(<MediaFrame kind="image" src={desk} alt="A desk with a plant" />);
  await expectNoAxeViolations(view.container);
});
