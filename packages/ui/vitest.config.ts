import { fileURLToPath } from 'node:url';
import { playwright } from '@vitest/browser-playwright';
import { defineConfig, mergeConfig } from 'vitest/config';
import viteConfig from './vite.config.ts';

const here = fileURLToPath(new URL('.', import.meta.url));

export default mergeConfig(viteConfig, defineConfig({
  root: here,
  test: {
    // Set by `npm run test:visual` and the CI visual job. See test/screenshot.ts.
    provide: { visual: process.env.ANAYA_VISUAL === '1' },
    include: ['src/**/*.test.{ts,tsx}', 'test/**/*.test.{ts,tsx}', 'gallery/**/*.test.{ts,tsx}'],
    setupFiles: ['test/setup.ts'],
    browser: {
      enabled: true,
      provider: playwright(),
      headless: true,
      viewport: { width: 1280, height: 800 },
      instances: [{ browser: 'chromium' }],
      // Failure screenshots. The default is a __screenshots__ folder, which holds the baselines here.
      screenshotDirectory: '.vitest/failures',
      expect: {
        toMatchScreenshot: {
          // 0.1 % of the pixels may differ, and anti-aliased edges are not counted.
          comparatorOptions: { allowedMismatchedPixelRatio: 0.001, includeAA: false },
          resolveScreenshotPath: ({ arg, ext }) => `${here}test/__screenshots__/${arg}${ext}`,
          resolveDiffPath: ({ arg, ext }) => `${here}test/__screenshot-diffs__/${arg}${ext}`,
        },
      },
    },
  },
}));
