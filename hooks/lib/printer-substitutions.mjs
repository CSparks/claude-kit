// The commands a printer's arguments run: the bodies of `$(...)`, `<(...)`, `>(...)` and backtick substitutions that sit
// outside single quotes. echo and printf only print the rest of their arguments, so that text is no command (KIT-T1805).
//
//   substitutionBodies(text) -> string[]   one entry per outermost substitution, in text order; a nested one stays in its parent

const OPENERS = new Set(['$', '<', '>']);

// Index of the `)` that closes the body starting at `from`, quotes and nested groups respected; text.length when none closes.
function closeParen(text, from) {
  let depth = 1;
  let quote = '';
  for (let i = from; i < text.length; i++) {
    const ch = text[i];
    if (quote) { if (ch === quote) quote = ''; else if (ch === '\\' && quote === '"') i++; continue; }
    if (ch === '\\') { i++; continue; }
    if (ch === '"' || ch === "'") quote = ch;
    else if (ch === '(') depth++;
    else if (ch === ')' && --depth === 0) return i;
  }
  return text.length;
}

function closeBacktick(text, from) {
  for (let i = from; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '`') return i;
  }
  return text.length;
}

export function substitutionBodies(text) {
  const bodies = [];
  let single = false;
  let double = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (single) { if (ch === "'") single = false; continue; }
    if (ch === '\\') { i++; continue; }
    if (ch === "'" && !double) { single = true; continue; }
    if (ch === '"') { double = !double; continue; }
    if (ch === '`') {
      const end = closeBacktick(text, i + 1);
      bodies.push(text.slice(i + 1, end));
      i = end;
    } else if (OPENERS.has(ch) && text[i + 1] === '(' && (ch === '$' || !double)) {
      const end = closeParen(text, i + 2);
      bodies.push(text.slice(i + 2, end));
      i = end;
    }
  }
  return bodies;
}
