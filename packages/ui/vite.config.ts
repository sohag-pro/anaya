import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { css, cssBuild } from './vite.shared.ts';

export default defineConfig({
  root: fileURLToPath(new URL('./gallery', import.meta.url)),
  plugins: [react()],
  // Map loads Leaflet in an effect. Listing it here bundles it up front, so the first map never reloads the page.
  optimizeDeps: { include: ['leaflet'] },
  css,
  build: {
    ...cssBuild,
    outDir: '../dist/gallery',
    emptyOutDir: true,
    // <use> does not load data: URLs, so the sprite must stay a file.
    assetsInlineLimit: (file: string) => (file.endsWith('.svg') ? false : undefined),
  },
});
