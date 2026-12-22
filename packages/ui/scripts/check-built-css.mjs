// Fails the build when the built CSS was compiled for older browsers than the browserslist query in
// vite.config.ts. The tests run native light-dark(), so the CSS that ships must keep it too.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const assets = join(import.meta.dirname, '..', 'dist', 'gallery', 'assets');
const files = readdirSync(assets).filter((file) => file.endsWith('.css'));
const library = join(import.meta.dirname, '..', 'dist', 'anaya-ui.css');
const css = files.map((file) => readFileSync(join(assets, file), 'utf8')).concat(existsSync(library) ? readFileSync(library, 'utf8') : []).join('\n');

const problems = [];
if (!existsSync(library)) problems.push(`no ${library}`);
if (files.length === 0) problems.push(`no CSS file in ${assets}`);
if (css.includes('--lightningcss-')) problems.push('it polyfills light-dark() with --lightningcss- variables');
if (!css.includes('light-dark(')) problems.push('it has no light-dark()');

if (problems.length > 0) {
  for (const problem of problems) console.error(`The built CSS is wrong: ${problem}.`);
  console.error('build.cssTarget in vite.config.ts must come from the browserslist query.');
  process.exit(1);
}
