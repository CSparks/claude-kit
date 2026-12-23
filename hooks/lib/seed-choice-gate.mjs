// seed-choice — on a RapidGame project an asset varies only through its declared dials (KIT-D210): a mesh script that
// rolls a size, part or colour from the seed hides a choice no dial can set. A warning, never a block: fine scatter
// (straw, scuffs) rolls the same way and is allowed. Check-id `seed-choice`.
//
//   seedChoices(source)                  -> [{ line, from, text, kind: 'roll' | 'label' }]; `from` is the line that
//                                           binds the seeded generator (`line` itself for a label or an inline roll)
//   inRapidGame(root)                    -> is `root` a game using rapid-game, or the framework checkout itself
//   seedChoiceWarning({ file, root, text, fragment, offset, skip }) -> '' or the warning for the lines `fragment`
//     wrote; `text` is the file after the write, `offset` the 0-based line the fragment starts at (null: all lines),
//     `skip(n)` whether the fragment's line n is excluded

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { consumesFramework } from './framework-scope.mjs';

const MAX_SHOWN = 5;
const SCRIPT = /\.rhai$/i;
const FRAMEWORK_MARKER = ['rust', 'assets', 'rg-meshkit-script'];
const SEED_NAME = /\b\w*seed\b/i;
const RNG_CALL = /\brng\s*\(/g;
const ROLL = 'pick|chance|below';
const INLINE_ROLL = new RegExp(`^\\s*\\.\\s*(?:${ROLL})\\s*\\(`);
const BINDING = /(?:\blet\s+)?\b([A-Za-z_]\w*)\s*=\s*$/;
const LABEL = /\blabel\s*[:=]\s*"((?:[^"\\\n]|\\.)*)"/g;
const ZERO_IS_SEED = /(?<![\w.])0\s*(?:=|:|is|means)?\s*(?:(?:by|from)\s+(?:the\s+)?)?seed(?:ed)?\b/i;

/** The source with comments blanked, and with `strings` the string contents too; offsets and newlines are kept. */
function blanked(source, strings) {
  const out = source.split('');
  const blank = (i) => { if (i < out.length && out[i] !== '\n') out[i] = ' '; };
  let i = 0;
  while (i < source.length) {
    const c = source[i];
    if (c === '"' || c === "'" || c === '`') {
      for (i++; i < source.length && source[i] !== c; i++) {
        if (source[i] === '\\') { if (strings) { blank(i); blank(i + 1); } i++; } else if (strings) blank(i);
      }
      i++;
    } else if (c === '/' && source[i + 1] === '/') {
      for (; i < source.length && source[i] !== '\n'; i++) blank(i);
    } else if (c === '/' && source[i + 1] === '*') {
      const end = source.indexOf('*/', i + 2);
      for (const stop = end < 0 ? source.length : end + 2; i < stop; i++) blank(i);
    } else i++;
  }
  return out.join('');
}

/** The index after the bracket that closes the block `from` sits in (`open`/`close`), or the end of the code. */
function closeOf(code, from, open, close) {
  for (let i = from, depth = 0; i < code.length; i++) {
    if (code[i] === open) depth++;
    else if (code[i] === close && depth-- === 0) return i + 1;
  }
  return code.length;
}

/** Offsets of each roll on a generator built from a seed, paired with the offset of the generator's construction. */
function seededRolls(code) {
  const rolls = new Map();
  for (const call of code.matchAll(RNG_CALL)) {
    const argAt = call.index + call[0].length;
    const after = closeOf(code, argAt, '(', ')');
    if (!SEED_NAME.test(code.slice(argAt, after - 1))) continue;
    if (INLINE_ROLL.test(code.slice(after))) { rolls.set(call.index, call.index); continue; }
    const name = BINDING.exec(code.slice(0, call.index))?.[1];
    if (!name) continue;
    let scope = code.slice(after, closeOf(code, after, '{', '}'));
    const shadow = scope.search(new RegExp(`\\blet\\s+${name}\\b`));
    if (shadow >= 0) scope = scope.slice(0, shadow);
    for (const roll of scope.matchAll(new RegExp(`(?<![\\w.])${name}\\s*\\.\\s*(?:${ROLL})\\s*\\(`, 'g'))) rolls.set(after + roll.index, call.index);
  }
  return rolls;
}

export function seedChoices(source) {
  const text = source.replace(/\r\n/g, '\n');
  const lines = text.split('\n');
  const lineOf = (at) => text.slice(0, at).split('\n').length;
  const found = new Map();
  const add = (kind, at, fromAt) => {
    const line = lineOf(at);
    if (!found.has(`${kind}:${line}`)) found.set(`${kind}:${line}`, { kind, line, from: lineOf(fromAt), text: lines[line - 1].trim() });
  };
  for (const [at, fromAt] of seededRolls(blanked(text, true))) add('roll', at, fromAt);
  for (const label of blanked(text, false).matchAll(LABEL)) if (ZERO_IS_SEED.test(label[1])) add('label', label.index, label.index);
  return [...found.values()].sort((a, b) => a.line - b.line);
}

export const inRapidGame = (root) => !!root && (consumesFramework(root) || existsSync(join(root, ...FRAMEWORK_MARKER)));

export function seedChoiceWarning({ file, root, text, fragment, offset, skip = () => false }) {
  try {
    if (!SCRIPT.test(file) || !inRapidGame(root)) return '';
    const span = fragment.split('\n').length;
    const written = (n) => offset === null || (n > offset && n <= offset + span && !skip(n - offset));
    const hits = seedChoices(text).filter((h) => written(h.line) || written(h.from));
    if (!hits.length) return '';
    const more = hits.length > MAX_SHOWN ? `\n  and ${hits.length - MAX_SHOWN} more line(s)` : '';
    return `WARN seed-choice (${file}): a choice rolled from the seed. On a RapidGame project an asset varies only through its declared dials (KIT-D210).\n` +
      hits.slice(0, MAX_SHOWN).map((h) => `  ${h.line}: ${h.text}`).join('\n') + more +
      '\n  Declare each choice as a dial (params) and read it from `p`; no dial value means "seeded". Keep the seed for fine scatter only (straw, scuffs, grain).';
  } catch {
    return '';
  }
}
