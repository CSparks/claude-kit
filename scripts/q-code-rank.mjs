// q-code-rank.mjs — the order and the opening row of a `q code` answer, shaped for a reader who
// keeps only its first lines (`| head`, KIT-T1625):
//   wholeHitTester(text, flags) -> (line) => bool   a match on the line that does not start inside
//                                                   an identifier (`ring::` in `crate::ring::`, not
//                                                   in `String::new`); null when every hit counts
//   answerHeader(perFile, rows) -> row | null       "N hit(s) in M file(s) under D/: a, b, …" ahead of
//                                                   an answer over several files longer than a head

/** A `head` with no count keeps this many lines; an answer longer than it opens with its file list. */
export const HEAD_LINES = 10;
const HEADER_FILES = 20;
const WORD = /\w/;

/** Tester for a line holding a match not embedded in a longer identifier, or null (fuzzy or invalid pattern). */
export function wholeHitTester(text, flags) {
  if (flags.fuzzy && !flags.regex) return null;
  let re;
  try {
    const src = flags.regex ? text : text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    re = new RegExp(src, flags.ignoreCase ? 'gi' : 'g');
  } catch {
    return null;
  }
  return (line) => {
    for (const m of line.matchAll(re)) {
      if (!m[0]) continue;
      if (!WORD.test(m[0][0]) || m.index === 0 || !WORD.test(line[m.index - 1])) return true;
    }
    return false;
  };
}

const commonDir = (paths) => {
  const parts = paths.map((p) => p.split('/').slice(0, -1));
  const first = parts[0] || [];
  let n = 0;
  while (n < first.length && parts.every((p) => p[n] === first[n])) n++;
  return first.slice(0, n).join('/');
};

/** The opening row of an answer spanning several files and more lines than a head keeps, else null. */
export function answerHeader(perFile, rows) {
  if (perFile.length < 2 || rows.length <= HEAD_LINES) return null;
  const hits = perFile.reduce((n, f) => n + f.hits.length, 0);
  const dir = commonDir(perFile.map((f) => f.path));
  const names = perFile.slice(0, HEADER_FILES).map((f) => (dir ? f.path.slice(dir.length + 1) : f.path));
  const more = perFile.length > HEADER_FILES ? `, +${perFile.length - HEADER_FILES} more` : '';
  return { loc: '', text: `${hits} hit(s) in ${perFile.length} file(s)${dir ? ` under ${dir}/` : ''}: ${names.join(', ')}${more}` };
}
