// Local Stylelint rules for the Anaya design system (design doc §11).
import { globSync, readFileSync } from 'node:fs';
import stylelint from 'stylelint';
import valueParser from 'postcss-value-parser';

const { createPlugin, utils } = stylelint;

const LENGTH_UNITS = new Set([
  'px', 'rem', 'em', 'ex', 'ch', 'lh', 'rlh', 'vw', 'vh', 'vi', 'vb', 'vmin', 'vmax',
  'dvh', 'svh', 'lvh', 'dvw', 'svw', 'lvw', 'dvi', 'dvb', 'svi', 'svb', 'lvi', 'lvb',
  'cqi', 'cqb', 'cqw', 'cqh', 'cqmin', 'cqmax', 'pt', 'pc', 'cm', 'mm', 'in', 'q',
]);

const TOP_LEVEL_AT_RULES = new Set(['layer', 'import', 'custom-media', 'charset']);

// Builds a plugin. `possible` is the Stylelint option validator for the primary option.
function ruleOf(name, messages, possible, rule, { primaryOptionArray = false } = {}) {
  const ruleName = `anaya/${name}`;
  const ruleMessages = utils.ruleMessages(ruleName, messages);
  const wrapped = (primary) => (root, result) => {
    if (!utils.validateOptions(result, ruleName, { actual: primary, possible })) return;
    rule(root, result, primary, ruleName, ruleMessages);
  };
  wrapped.ruleName = ruleName;
  wrapped.messages = ruleMessages;
  wrapped.primaryOptionArray = primaryOptionArray;
  return createPlugin(ruleName, wrapped);
}

const LAYER_NAMES = new Set(['reset', 'tokens', 'base', 'layout', 'components', 'themes']);

const layered = ruleOf('layered', {
  unlayered: (what) => `Unexpected ${what} outside a layer`,
  badImport: (params) => `Unexpected @import ${params}: import with layer(<name>), where name is one of ${[...LAYER_NAMES].join(', ')}`,
  strayLayer: () => 'Unexpected @layer: only anaya-ui.css declares layers, and each import supplies its own',
  badLayer: (name) => `Unexpected layer "${name}": the layer set is ${[...LAYER_NAMES].join(', ')}`,
}, [true, false], (root, result, primary, ruleName, messages) => {
  if (!primary) return;
  const file = root.source?.input.file ?? '';
  if (!/(^|[\\/])anaya-ui\.css$/.test(file)) {
    // Imported stylesheets take their layer from the @import, so a top-level @layer would nest as X.X (§6.4).
    root.each((node) => {
      if (node.type === 'atrule' && node.name.toLowerCase() === 'layer') {
        utils.report({ message: messages.strayLayer(), node, result, ruleName });
      }
    });
    return;
  }
  root.each((node) => {
    if (node.type === 'comment') return;
    if (node.type === 'atrule' && node.name.toLowerCase() === 'import') {
      const match = /\slayer\(\s*([^)\s]*)\s*\)/i.exec(node.params);
      if (!match || !LAYER_NAMES.has(match[1])) {
        utils.report({ message: messages.badImport(node.params), node, result, ruleName });
      }
      return;
    }
    if (node.type === 'atrule' && node.name.toLowerCase() === 'layer') {
      for (const name of node.params.split(',').map((n) => n.trim()).filter(Boolean)) {
        if (!LAYER_NAMES.has(name.split('.')[0])) {
          utils.report({ message: messages.badLayer(name), node, result, ruleName });
        }
      }
      return;
    }
    if (node.type === 'atrule' && TOP_LEVEL_AT_RULES.has(node.name.toLowerCase())) return;
    const what = node.type === 'atrule' ? `@${node.name}` : node.type === 'rule' ? `rule "${node.selector}"` : node.type;
    utils.report({ message: messages.unlayered(what), node, result, ruleName });
  });
});

const noRefTokens = ruleOf('no-ref-tokens', { found: (name) => `Unexpected ${name}: only tokens/ files read --ref-* tokens` }, [true, false], (root, result, primary, ruleName, messages) => {
  if (!primary) return;
  root.walkDecls((decl) => {
    valueParser(decl.value).walk((node) => {
      if (node.type !== 'function' || node.value !== 'var') return;
      const first = node.nodes[0];
      if (first && first.type === 'word' && first.value.startsWith('--ref-')) {
        utils.report({ message: messages.found(first.value), node: decl, word: first.value, result, ruleName });
      }
    });
  });
});

const noBareNumbers = ruleOf('no-bare-numbers', { found: (n) => `Unexpected unitless number ${n}: only 0 and 1 are allowed` }, [true, false], (root, result, primary, ruleName, messages) => {
  if (!primary) return;
  root.walkDecls((decl) => {
    valueParser(decl.value).walk((node) => {
      if (node.type !== 'word') return;
      const unit = valueParser.unit(node.value);
      if (!unit || unit.unit !== '') return;
      if (!/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(node.value)) return;
      const n = Number(node.value);
      if (n === 0 || n === 1) return;
      utils.report({ message: messages.found(node.value), node: decl, word: node.value, result, ruleName });
    });
  });
});

const scaleLiterals = ruleOf('scale-literals', { found: (prop, v) => `Unexpected literal ${v} in ${prop}: use a token from the scale` }, (value) => Array.isArray(value) && value.every((p) => typeof p === 'string'), (root, result, primary, ruleName, messages) => {
  const patterns = primary.map((p) => new RegExp(p));
  root.walkDecls(/^--/, (decl) => {
    if (!patterns.some((re) => re.test(decl.prop))) return;
    valueParser(decl.value).walk((node) => {
      if (node.type !== 'word') return;
      const unit = valueParser.unit(node.value);
      if (!unit || !LENGTH_UNITS.has(unit.unit.toLowerCase())) return;
      if (Number(unit.number) === 0) return;
      utils.report({ message: messages.found(decl.prop, node.value), node: decl, word: node.value, result, ruleName });
    });
  });
}, { primaryOptionArray: true });

let declaredTokens;
function tokensDeclaredIn(globs) {
  if (!declaredTokens) {
    declaredTokens = new Set();
    for (const file of globs.flatMap((g) => globSync(g))) {
      for (const m of readFileSync(file, 'utf8').matchAll(/(--[\w-]+)\s*:/g)) declaredTokens.add(m[1]);
    }
  }
  return declaredTokens;
}

// The first argument of every var() must be a token declared in the token files, even when a fallback follows.
const fallbackFirstArg = ruleOf('fallback-first-arg', { unknown: (name) => `Unexpected var(${name}): not declared in any tokens file` }, (value) => Array.isArray(value) && value.every((p) => typeof p === 'string'), (root, result, primary, ruleName, messages) => {
  const declared = tokensDeclaredIn(primary);
  root.walkDecls((decl) => {
    valueParser(decl.value).walk((node) => {
      if (node.type !== 'function' || node.value !== 'var') return;
      const first = node.nodes[0];
      if (first && first.type === 'word' && !declared.has(first.value)) {
        utils.report({ message: messages.unknown(first.value), node: decl, word: first.value, result, ruleName });
      }
    });
  });
}, { primaryOptionArray: true });

export default [layered, noRefTokens, noBareNumbers, scaleLiterals, fallbackFirstArg];
