// One forward scan of a source text for its non-code spans (string, template, regex and comment), which pre-write's
// checks blank to spaces; newlines stay, so line numbers and character offsets are unchanged. A single scan, not a
// per-line regex, spans multi-line templates and /* */ blocks. Covers JS/TS/C-family ("…", '…', `…` with \ escapes,
// // and /* */), shell/python/ruby (# line) and SQL/Lua/Ada (-- line).

// Keywords a regex literal may directly follow (`return /x/`); after any other identifier `/` is division.
const REGEX_AFTER = new Set(['return', 'case', 'typeof', 'in', 'of', 'delete', 'void', 'do', 'else']);

// A template interpolation that closes on its own line and holds no nested template, brace or comment, so the
// template reads as flat text up to its next backtick.
const FLAT_INTERPOLATION = /\$\{(?:[^`{}'"\n/]|'(?:\\.|[^'\\\n`{}])*'|"(?:\\.|[^"\\\n`{}])*"|\/(?![/*]))*\}/y;
function flatInterpolationAt(src, at) {
  FLAT_INTERPOLATION.lastIndex = at;
  return FLAT_INTERPOLATION.test(src);
}

// `lost` is true when a string never closed, a quoted one crossed a line, or a template holds an interpolation the
// flat reading cannot vouch for: the scanner cannot tell every string from the code and comments around it.
function scan(src, { keepComments, hashAndDashComments }) {
  const out = Array.from(src);
  const blank = (i) => { if (out[i] !== '\n') out[i] = ' '; };
  const blankComment = keepComments ? () => {} : blank;
  let lost = false;
  let i = 0;
  let prev = '('; // last structural char: drives the regex-vs-division call (KIT-T077)
  let word = ''; // trailing identifier, for the keyword check
  const n = src.length;
  const toLineEnd = () => { while (i < n && src[i] !== '\n') { blankComment(i); i++; } };
  while (i < n) {
    const c = src[i];
    const d = src[i + 1];
    if (c === '"' || c === "'" || c === '`') {
      const quote = c;
      i++;
      while (i < n && src[i] !== quote) {
        if (src[i] === '\\') { blank(i); if (i + 1 < n) blank(i + 1); i += 2; continue; }
        if (src[i] === '\n' && quote !== '`') lost = true;
        if (quote === '`' && src.startsWith('${', i) && !flatInterpolationAt(src, i)) lost = true;
        blank(i); i++;
      }
      if (i >= n) lost = true;
      i++; // closing quote (or EOF)
      prev = quote; // a `/` right after a string is division, not a regex
      continue;
    }
    if (c === '/' && d === '/') { toLineEnd(); continue; }
    // Regex literal (KIT-T077): `/` is a regex START only after an operator/opener; after an identifier or number it
    // is division, which stays visible. A newline before the closing `/` means a misjudgement: blank nothing.
    if (c === '/' && d !== '*' && (/[=(,[{;:!&|?+\-*%<>^~]/.test(prev) || REGEX_AFTER.has(word))) {
      let j = i + 1;
      let inClass = false;
      while (j < n && src[j] !== '\n') {
        const ch = src[j];
        if (ch === '\\') { j += 2; continue; }
        if (ch === '[') inClass = true;
        else if (ch === ']') inClass = false;
        else if (ch === '/' && !inClass) break;
        j++;
      }
      if (j < n && src[j] === '/') {
        while (i <= j) { blank(i); i++; }
        while (i < n && /[a-z]/.test(src[i])) { blank(i); i++; } // flags
        prev = ')'; // a regex VALUE ends like a closing expression
        continue;
      }
    }
    if (hashAndDashComments && (c === '#' || (c === '-' && d === '-'))) { toLineEnd(); continue; }
    if (c === '/' && d === '*') {
      blankComment(i); blankComment(i + 1); i += 2;
      while (i < n && !(src[i] === '*' && src[i + 1] === '/')) { blankComment(i); i++; }
      if (i < n) { blankComment(i); blankComment(i + 1); i += 2; }
      continue;
    }
    if (!/\s/.test(c)) prev = c;
    if (/[A-Za-z_$]/.test(c)) word += c;
    else if (!/\s/.test(c)) word = ''; // whitespace keeps the word (`return /x/`)
    i++;
  }
  return { text: out.join(''), lost };
}

/** Every non-code span blanked. */
export const codeOnly = (src) => scan(src, { keepComments: false, hashAndDashComments: true }).text;

/**
 * JS/TS source with string and regex contents blanked and comments kept (KIT-T2253); null when the scanner lost its
 * place, so the caller cannot tell a string from a comment.
 */
export function stringsBlanked(src) {
  const { text, lost } = scan(src, { keepComments: true, hashAndDashComments: false });
  return lost ? null : text;
}
