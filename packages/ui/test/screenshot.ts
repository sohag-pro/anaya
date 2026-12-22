import { expect } from 'vitest';
import { page } from 'vitest/browser';
import type { RenderResult } from 'vitest-browser-react';

/**
 * Compares the rendered view with `test/__screenshots__/<name>.png`. The tolerance and the paths are in
 * vitest.config.ts. Only `*visual.test.tsx` files may call it: run them with `npm run test:visual`.
 */
export async function snapshot(view: RenderResult, name: string): Promise<void> {
  await document.fonts.ready;
  await expect.element(page.elementLocator(view.container)).toMatchScreenshot(name);
}
