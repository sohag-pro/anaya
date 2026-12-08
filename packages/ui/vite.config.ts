import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import browserslist from 'browserslist';
import { browserslistToTargets, type Targets } from 'lightningcss';
import { defineConfig } from 'vite';

const browsers =
  'last 2 Chrome major versions, last 2 Edge major versions, last 2 Firefox major versions, last 2 Safari major versions, last 2 iOS major versions';
const targets = browserslistToTargets(browserslist(browsers));

// The esbuild names Vite's build.cssTarget uses for the Lightning CSS browsers.
const esbuildNames: Partial<Record<string, string>> = {
  chrome: 'chrome',
  edge: 'edge',
  firefox: 'firefox',
  ie: 'ie',
  ios_saf: 'ios',
  opera: 'opera',
  safari: 'safari',
};

/** The same targets in esbuild form, such as chrome157 and ios26.0. */
function esbuildTargets(lightning: Targets): string[] {
  return Object.entries(lightning).map(([browser, version]) => {
    const name = esbuildNames[browser];
    if (name === undefined || typeof version !== 'number') throw new Error(`build.cssTarget has no name for ${browser}`);
    return `${name}${version >> 16}.${(version >> 8) & 0xff}`;
  });
}

export default defineConfig({
  root: fileURLToPath(new URL('./gallery', import.meta.url)),
  plugins: [react()],
  css: {
    transformer: 'lightningcss',
    lightningcss: { targets, drafts: { customMedia: true } },
  },
  build: {
    // Vite's CSS minify step compiles for build.cssTarget, not for the Lightning CSS targets above.
    cssTarget: esbuildTargets(targets),
    cssMinify: 'lightningcss', outDir: '../dist/gallery', emptyOutDir: true,
    // <use> does not load data: URLs, so the sprite must stay a file.
    assetsInlineLimit: (file: string) => (file.endsWith('.svg') ? false : undefined),
  },
});
