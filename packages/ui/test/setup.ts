import { afterEach } from 'vitest';
import { page } from 'vitest/browser';
import '../src/anaya-ui.css';
import { emulateMedia, emulateTouch } from './css';

const attributes = ['data-accent', 'data-text-size', 'data-transparency', 'data-contrast', 'data-motion', 'dir', 'style'];

afterEach(async () => {
  const root = document.documentElement;
  for (const name of attributes) root.removeAttribute(name);
  document.querySelectorAll('meta[name="color-scheme"], style[data-test]').forEach((el) => el.remove());
  await emulateMedia({});
  await emulateTouch(false);
  await page.viewport(1280, 800);
});
