// printed-strings — blanks the content of the quoted strings a PowerShell line only prints (KIT-T2244): their words are no
// commands. Bash runs a leading quoted word, and its echo and printf are judged as printers elsewhere.
//
//   maskPrintedStrings(command, shell) -> the command, each proven printed string's content replaced, same length
//
// Proven: a statement outside every bracket, with no pipe or `&` on either side, that is a bare string (alone or as the format
// of `-f`) or a print command (`Write-Output`, `Write-Host`, `echo`, `printf`) over strings. A double-quoted string holding
// `$(` stays. A line with a comment, a here-string, a stop-parsing token, a typographic quote, a definition or alias that could
// rename a print command, or unmatched quotes or brackets is returned unchanged.

const UNREAD = /@["']|--%|[\u2018-\u201f]|(?<![\w-])(?:function|filter|set-alias|new-alias|sal|nal)(?![\w-])/i;
const STRING = String.raw`(?:'(?:[^']|'')*'|"(?:[^"\x60]|\x60[\s\S]|"")*")`;
const BARE = new RegExp(String.raw`^\s*(?<head>${STRING})(?:\s+-f\s+(?<rest>[\s\S]+?))?\s*$`, 'i');
const PRINT_OPTION = String.raw`-NoNewline|-(?:Foreground|Background)Color\s+[A-Za-z]+`;
const PRINT = new RegExp(String.raw`^\s*(?:write-output|write-host|echo|printf)(?:\s*,?\s*(?<![\w-])(?:${STRING}|${PRINT_OPTION}))+\s*$`, 'i');
const EACH_STRING = new RegExp(STRING, 'g');
// After `-f`: another operator, a script block or a redirect may hand the string on.
const HANDS_ON = /[{}<>]|\s-[A-Za-z]/;
const OPENERS = { '(': ')', '{': '}', '[': ']' };
const CLOSERS = new Set(Object.values(OPENERS));
const FILLER = 'x';

/** The top-level statements `{ from, to, before, after }`, `before` and `after` the separator around each; null when unread. */
function statements(text) {
  const out = [];
  const open = [];
  let quote = '';
  let from = 0;
  let before = ';';
  const cut = (at, separator, width) => {
    out.push({ from, to: at, before, after: separator });
    from = at + width;
    before = separator;
  };
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (ch === '`' && quote !== "'") { i++; continue; }
    if (quote) { if (ch === quote) quote = ''; continue; }
    if (ch === '"' || ch === "'") quote = ch;
    else if (ch === '#') return null;
    else if (OPENERS[ch]) open.push(OPENERS[ch]);
    else if (CLOSERS.has(ch)) { if (open.pop() !== ch) return null; }
    else if (!open.length && (ch === ';' || ch === '\n')) cut(i, ';', 1);
    else if (!open.length && (ch === '|' || ch === '&')) {
      const doubled = text[i + 1] === ch;
      cut(i, doubled ? ';' : ch, doubled ? 2 : 1);
      if (doubled) i++;
    }
  }
  if (quote || open.length) return null;
  cut(text.length, ';', 0);
  return out;
}

/** The `[from, to)` spans inside the quotes of the strings one statement prints. */
function printed(text, from) {
  const spans = (part, at) => [...part.matchAll(EACH_STRING)]
    .filter((found) => !(found[0].startsWith('"') && found[0].includes('$(')))
    .map((found) => [at + found.index + 1, at + found.index + found[0].length - 1]);
  const bare = BARE.exec(text);
  if (bare) return HANDS_ON.test(bare.groups.rest ?? '') ? [] : spans(bare.groups.head, from + text.indexOf(bare.groups.head));
  return PRINT.test(text) ? spans(text, from) : [];
}

// A statement that starts a line with `|` continues the pipeline of the one before it.
function pipedOn(list, index, text) {
  const next = list.slice(index + 1).find((part) => text.slice(part.from, part.to).trim() || part.after === '|');
  return Boolean(next) && !text.slice(next.from, next.to).trim();
}

export function maskPrintedStrings(command, shell) {
  const text = String(command);
  if (shell !== 'powershell' || UNREAD.test(text)) return text;
  const list = statements(text) ?? [];
  const spans = list.flatMap((part, index) => {
    if (part.before !== ';' || part.after !== ';' || pipedOn(list, index, text)) return [];
    return printed(text.slice(part.from, part.to), part.from);
  });
  return spans.reduce((out, [from, to]) => `${out.slice(0, from)}${out.slice(from, to).replace(/[^\r\n]/g, FILLER)}${out.slice(to)}`, text);
}
