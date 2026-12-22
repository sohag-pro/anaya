// Checks that each theme file declares one set of values under every trigger: the data attribute rule,
// the media query rule and, where present, the `@supports not` rule. A change to one copy must reach the others.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const files = ['transparency.css', 'contrast.css', 'motion.css'];

/** Splits `text` into top-level `prelude { body }` blocks, tracking nested braces. */
function blocks(text) {
  const out = [];
  let depth = 0;
  let start = 0;
  let open = -1;
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === '{') {
      if (depth === 0) open = i;
      depth += 1;
    } else if (text[i] === '}') {
      depth -= 1;
      if (depth === 0) {
        out.push({ prelude: text.slice(start, open).trim(), body: text.slice(open + 1, i) });
        start = i + 1;
      }
    }
  }
  return out;
}

/** Declarations as `name -> value`, from a rule body with no nesting. */
function declarations(body) {
  const map = new Map();
  for (const part of body.split(';')) {
    const colon = part.indexOf(':');
    if (colon === -1) continue;
    map.set(part.slice(0, colon).trim(), part.slice(colon + 1).trim());
  }
  return map;
}

/** Returns one message per mismatch for a theme file's source text. */
export function findDrift(name, css) {
  const stripped = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const top = blocks(stripped);
  const attribute = top.find((b) => b.prelude.startsWith(':root[data-'));
  if (!attribute) return [`${name}: no :root[data-...] rule found`];
  const reference = declarations(attribute.body);
  if (reference.size === 0) return [`${name}: the attribute rule declares nothing`];

  const copies = [];
  for (const block of top) {
    if (block === attribute) continue;
    if (!block.prelude.startsWith('@media') && !block.prelude.startsWith('@supports')) continue;
    const inner = blocks(block.body).find((b) => b.prelude === ':root');
    if (!inner) return [`${name}: ${block.prelude} holds no :root rule`];
    copies.push({ prelude: block.prelude, map: declarations(inner.body) });
  }
  if (!copies.some((c) => c.prelude.startsWith('@media'))) return [`${name}: no @media copy found`];

  const problems = [];
  for (const copy of copies) {
    for (const [token, value] of reference) {
      if (!copy.map.has(token)) problems.push(`${name}: ${token} is missing from ${copy.prelude}`);
      else if (copy.map.get(token) !== value) {
        problems.push(`${name}: ${token} differs in ${copy.prelude}: "${copy.map.get(token)}" is not "${value}"`);
      }
    }
    for (const token of copy.map.keys()) {
      if (!reference.has(token)) problems.push(`${name}: ${token} is in ${copy.prelude} but not in the attribute rule`);
    }
  }
  return problems;
}

const here = dirname(fileURLToPath(import.meta.url));
const directory = process.env.CSS_DRIFT_DIR ?? join(here, '..', 'src', 'tokens', 'themes');
const problems = files.flatMap((file) => findDrift(file, readFileSync(join(directory, file), 'utf8')));
if (problems.length > 0) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`css drift: ${files.length} theme files in lockstep`);
