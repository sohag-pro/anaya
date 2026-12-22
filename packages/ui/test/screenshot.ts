import { expect, inject } from 'vitest';
import { page } from 'vitest/browser';
import type { RenderResult } from 'vitest-browser-react';

declare module 'vitest' {
  export interface ProvidedContext {
    visual: boolean;
  }
}

/**
 * Compares the rendered view with `test/__screenshots__/<name>.png`. The tolerance and the paths are in
 * vitest.config.ts. The baselines only match the Playwright Linux image, so this does nothing anywhere
 * else: run `npm run test:visual` from the repository root.
 */
export async function snapshot(view: RenderResult, name: string): Promise<void> {
  if (!inject('visual')) return;
  await document.fonts.ready;
  await expect.element(page.elementLocator(view.container)).toMatchScreenshot(name);
}
