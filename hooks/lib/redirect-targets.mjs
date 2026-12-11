// redirect-targets.mjs — the file every `>` or `>>` of a command names (KIT-T1906). The target is read as the shell reads a word, so
// adjacent pieces join (`"a"b`, `'src/'"x.py"`, `"$TEMP"/../repo/x.py`) and a quoted span holding a space stays whole. Text the lexer
// cannot read as one word (a quote that never closes, an ambiguous escape) is judged both ways: the first span or run, and the raw run.
// Under bash a word is judged as written and with its escapes resolved, as the shell resolves them.
//
//   redirectTargets(text, outsideQuotes, shell?) -> string[]   one target per redirect, a fallback adding more
//     outsideQuotes  a `>` inside a quoted span is skipped
//     shell          'bash' | 'powershell' | 'cmd' | '': the lexer's rules; under 'bash' a backslash outside single quotes escapes

import { lex } from './shell-lexer.mjs';

// A quoted span read whole, else a run up to whitespace (a backslash before whitespace escapes it).
const SPAN_OR_RUN = /^(?:"(?<double>[^"]*)"|'(?<single>[^']*)'|["']?(?<bare>(?:\\\s|[^\s"'|;&<>)`])+))/;
const OPERATOR = /(?<![-=])>>?\s*/g;
const NO_TARGET = /^[|;&<>)`]/;
const RAW_RUN = /^[^\s|;&<>)`]+/;
const QUOTE_CHARACTERS = /["'`]/g;
const SUBSTITUTION = /\$\(|`/;
const TARGET_WINDOW = 512;

const quotedPositions = (text, bashEscapes) => {
  const quoted = new Array(text.length).fill(false);
  let open = '';
  for (let i = 0; i < text.length; i++) {
    quoted[i] = open !== '' || text[i] === '"' || text[i] === "'";
    if (bashEscapes && text[i] === '\\' && open !== "'") { quoted[i + 1] = true; i++; continue; }
    if (open) { if (text[i] === open) open = ''; } else if (text[i] === '"' || text[i] === "'") open = text[i];
  }
  return quoted;
};

const firstSpan = (rest) => {
  const groups = SPAN_OR_RUN.exec(rest)?.groups;
  return groups ? groups.double ?? groups.single ?? groups.bare : null;
};

function targetsAt(rest, shell) {
  const window = rest.slice(0, TARGET_WINDOW);
  const { tokens, marks } = lex(window, { shell });
  const word = tokens.find((t) => t.kind === 'word');
  const cut = rest.length > window.length && word?.end >= window.length;
  const readable = word && word.start === 0 && !cut && !marks.some((m) => m.at < word.end);
  if (readable) {
    const spellings = shell === 'bash' ? [word.literal, word.value] : [word.literal];
    return SUBSTITUTION.test(word.raw) ? [...spellings, firstSpan(rest), word.raw] : spellings;
  }
  return [firstSpan(rest), RAW_RUN.exec(rest)?.[0].replace(QUOTE_CHARACTERS, '')];
}

export function redirectTargets(text, outsideQuotes, shell = '') {
  const quoted = outsideQuotes ? quotedPositions(text, shell === 'bash') : [];
  return [...text.matchAll(OPERATOR)].filter((m) => !quoted[m.index]).flatMap((m) => {
    const rest = text.slice(m.index + m[0].length);
    return !rest || NO_TARGET.test(rest) ? [] : [...new Set(targetsAt(rest, shell).filter((target) => typeof target === 'string' && target))];
  });
}
