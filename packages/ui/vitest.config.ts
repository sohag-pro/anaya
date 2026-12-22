import { fileURLToPath } from 'node:url';
import { playwright } from '@vitest/browser-playwright';
import { configDefaults, defineConfig, mergeConfig } from 'vitest/config';
import viteConfig from './vite.config.ts';

const here = fileURLToPath(new URL('.', import.meta.url));

export default mergeConfig(viteConfig, defineConfig({
  root: here,
  test: {
    // The screenshot baselines only match the Playwright Linux image. `npm run test:visual` and the CI visual
    // job set ANAYA_VISUAL there; everywhere else the screenshot tests are left out.
    // bundle-size.test.ts reads the build output with Node, so `npm run size:check` runs it instead.
    exclude: [
      ...configDefaults.exclude,
      'test/bundle-size.test.ts',
      ...(process.env.ANAYA_VISUAL === '1' ? [] : ['**/*visual.test.tsx']),
    ],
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
          // A pixel differs from a grey step of about 6 levels up (threshold), and anti-aliased edges are not
          // counted. The stricter of the two allowances applies: 0.1 % of the image or 50 pixels.
          comparatorOptions: { threshold: 0.02, includeAA: false, allowedMismatchedPixelRatio: 0.001, allowedMismatchedPixels: 50 },
          resolveScreenshotPath: ({ arg, ext }) => `${here}test/__screenshots__/${arg}${ext}`,
          resolveDiffPath: ({ arg, ext }) => `${here}test/__screenshot-diffs__/${arg}${ext}`,
        },
      },
    },
  },
}));
