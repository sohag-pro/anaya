import { css, cssBuild } from '@anaya/ui/vite';
import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { copyFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';

/**
 * In dev the page comes from the Rust server and assets from Vite's port, and SVG <use> never follows a
 * cross-origin URL. So dev serves the icon sprite from public/, on the page's own origin. Builds are same-origin.
 */
function sameOriginIconSprite(): Plugin {
  const sprite = fileURLToPath(new URL('./packages/ui/src/icons/sprite.svg', import.meta.url));
  const copy = () => {
    mkdirSync('public/dev', { recursive: true });
    copyFileSync(sprite, 'public/dev/sprite.svg');
  };
  return {
    name: 'anaya-same-origin-icon-sprite',
    apply: 'serve',
    enforce: 'pre',
    configureServer(server) {
      copy();
      server.watcher.add(sprite);
      server.watcher.on('change', (file) => file === sprite && copy());
    },
    load(id) {
      if (id.endsWith('sprite.svg?url')) return "export default '/dev/sprite.svg';";
    },
  };
}

export default defineConfig(({ isSsrBuild }) => ({
  plugins: [
    sameOriginIconSprite(),
    laravel({
      input: 'resources/js/app.tsx',
      refresh: ['resources/views/**'],
      detectTls: false,
    }),
    inertia(),
    react(),
  ],
  css,
  build: {
    ...cssBuild,
    // <use> does not load data: URLs, so the icon sprite must stay a file.
    assetsInlineLimit: (file: string) => (file.endsWith('.svg') ? false : undefined),
  },
  ssr: isSsrBuild ? { noExternal: true } : undefined,
  server: {
    host: 'localhost',
    watch: { ignored: ['**/storage/**', '**/target/**'] },
  },
}));
