// heredoc-split.mjs — separates the heredoc bodies of a shell line from the commands around them (KIT-T1967).
//   splitHeredocs(cmd) -> { bare, bodies: [{ text, expands }] } | null
//   bare: the line without each body and its terminator line; `expands`: the delimiter is unquoted, so `$(...)` runs in the body;
//   null: an opener has no terminator line. A `<<` in a quote, a comment, behind a backslash or in `<<<` opens nothing.

const OPENER = /^<<(?<dash>-?)[ \t]*(?:'(?<single>[^'\n]+)'|"(?<double>[^"\n]+)"|(?<bare>[^\s;|&)<>'"]+))/;
const COMMENT_START = /[\s;|&(]/;

/** The body lines that follow `from` up to the terminator line, or null when none ends them: { body, next }. */
function bodyFrom(cmd, from, { word, dash }) {
  let at = from;
  while (at < cmd.length) {
    const end = cmd.indexOf('\n', at);
    const line = cmd.slice(at, end < 0 ? cmd.length : end);
    const next = end < 0 ? cmd.length : end + 1;
    if ((dash ? line.replace(/^\t+/, '') : line) === word) return { body: cmd.slice(from, at), next };
    at = next;
  }
  return null;
}

const heredocOf = ({ dash, single, double, bare }) => ({ word: single ?? double ?? bare, dash: dash === '-', expands: bare !== undefined });

export function splitHeredocs(cmd) {
  const text = String(cmd);
  let bare = '';
  let quote = '';
  let pending = [];
  const bodies = [];
  for (let i = 0; i < text.length;) {
    const ch = text[i];
    if (quote) { bare += ch; if (ch === quote) quote = ''; i++; continue; }
    if (ch === '\\') { bare += text.slice(i, i + 2); i += 2; continue; }
    if (ch === '"' || ch === "'") { quote = ch; bare += ch; i++; continue; }
    if (ch === '#' && COMMENT_START.test(text[i - 1] || ' ')) {
      const end = text.indexOf('\n', i);
      const stop = end < 0 ? text.length : end;
      bare += text.slice(i, stop);
      i = stop;
      continue;
    }
    const opener = ch === '<' && text[i + 1] === '<' && text[i - 1] !== '<' && text[i + 2] !== '<' ? OPENER.exec(text.slice(i)) : null;
    if (opener) {
      pending.push(heredocOf(opener.groups));
      bare += opener[0];
      i += opener[0].length;
      continue;
    }
    bare += ch;
    i++;
    if (ch !== '\n' || !pending.length) continue;
    for (const heredoc of pending) {
      const found = bodyFrom(text, i, heredoc);
      if (!found) return null;
      bodies.push({ text: found.body, expands: heredoc.expands });
      i = found.next;
    }
    pending = [];
  }
  return pending.length ? null : { bare, bodies };
}
