// The library build: one stylesheet and the sprite, for static sketches (§6.7) and for step 4 to link.
// It runs after the gallery build and leaves dist/gallery alone.
import { copyFileSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';
import { css, cssBuild } from './vite.shared.ts';

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

/** The build needs a script entry to start from. Only the stylesheet and the sprite are kept. */
function stylesheetAndSprite(): Plugin {
  return {
    name: 'anaya-stylesheet-and-sprite',
    closeBundle() {
      rmSync(here('./dist/unused.js'), { force: true });
      copyFileSync(here('./src/icons/sprite.svg'), here('./dist/sprite.svg'));
    },
  };
}

export default defineConfig({
  root: here('.'),
  publicDir: false,
  // Relative, so the font urls in the stylesheet work wherever dist/ is served from.
  base: './',
  plugins: [stylesheetAndSprite()],
  css,
  build: {
    ...cssBuild,
    outDir: 'dist',
    emptyOutDir: false,
    // Not build.lib: library mode inlines every asset, and the fonts must stay files.
    assetsInlineLimit: (file: string) => (file.endsWith('.svg') ? false : undefined),
    rolldownOptions: {
      input: { unused: here('./src/styles-entry.ts') },
      output: {
        entryFileNames: '[name].js',
        assetFileNames: (asset) => (asset.names.some((name) => name.endsWith('.css')) ? 'anaya-ui.css' : 'assets/[name]-[hash][extname]'),
      },
    },
  },
});
