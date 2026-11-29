// redirect-operands.mjs — one command's tokens with its redirections taken out, so the file operands a gate reads are the
// files the command reads. `2>/dev/null`, `2>&1`, `> out.txt` and `>>log` name where output goes and are dropped; an input
// redirect (`< file`, `<file`) names a file the command reads and stays as an operand. A quoted `'>'` is a word, not a redirect.
//
//   withoutRedirects(['grep', '-c', 'x', 'a.log', '2>/dev/null']) -> ['grep', '-c', 'x', 'a.log']

const DUPLICATE = /^\d*>&(?:\d+|-)$/;
const OUTPUT_SPLIT = /^(?:\d*|&)>>?$/;
const OUTPUT_ATTACHED = /^(?:\d*|&)>>?[^&>]/;
const INPUT_SPLIT = /^\d*<$/;
const INPUT_ATTACHED = /^\d*<(?<file>[^<&].*)$/;

export function withoutRedirects(tokens) {
  const out = [];
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (DUPLICATE.test(t) || OUTPUT_ATTACHED.test(t)) continue;
    if (OUTPUT_SPLIT.test(t)) { i++; continue; }
    if (INPUT_SPLIT.test(t)) { if (i + 1 < tokens.length) out.push(tokens[++i]); continue; }
    const input = INPUT_ATTACHED.exec(t);
    out.push(input ? input.groups.file : t);
  }
  return out;
}
