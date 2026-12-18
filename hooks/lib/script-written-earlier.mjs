// script-written-earlier.mjs — whether an earlier segment of the same command may write the shell script a later segment runs
// (KIT-T2130). The scan reads a script as it is on disk before the command runs, so `cp evil.sh ok.sh && bash ok.sh` would run text it
// never saw. A script the command touches first is refused as unreadable. A redirect into the script counts whoever leads the segment.
//
//   writtenEarlier(script, ctx) -> '' | 'authored' | 'may-write'
//     A segment before `ctx.at` that is led by a reader or a harmless builtin never writes. One that touches the script is a
//     heredoc-fed `cat` or `tee` ('authored': the written-script scan reads that body) or may write it. A segment touches the script
//     when one of its words is the script, shares its file name, holds the name inside quoted code, is a folder the script stands in
//     (`cp -r base after` then `after/run.sh`), or is a variable or glob left open.

import { expandVariables } from './shell-variables.mjs';
import { lex } from './shell-lexer.mjs';

const HARMLESS_LEAD = /^(?:cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|\[|md5sum|sha\d*sum|cd|pushd|popd|mkdir|true|false|pwd|export|set|shift|exit|return|:)$/i;
const HEREDOC_WRITER = /^(?:cat|tee)$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const OPEN_WORD = /[$`*?[]/;

const slashed = (path) => String(path).replace(/\\/g, '/');
const fileName = (path) => slashed(path).replace(/.*\//, '');

function touches(word, script) {
  const w = slashed(word);
  if (!w || w.startsWith('-')) return false;
  const name = fileName(script);
  return w === script || fileName(w) === name || w.includes(name) || OPEN_WORD.test(w) || (w !== '.' && w !== '/' && script.startsWith(`${w.replace(/\/$/, '')}/`));
}

function touch(text, script, ctx) {
  const { tokens } = lex(expandVariables(text, ctx.vars, ctx.shell), { shell: ctx.shell });
  const words = tokens.filter((t) => t.kind === 'word').map((t) => t.value);
  const outputs = tokens.flatMap((t, i) => (t.kind === 'word' && tokens[i - 1]?.kind === 'redirect' && tokens[i - 1].op.includes('>') ? [t.value] : []));
  const lead = words.find((w) => !ASSIGNMENT.test(w));
  if (!lead) return '';
  const name = fileName(lead);
  if (HARMLESS_LEAD.test(name) && !outputs.some((w) => touches(w, script))) return '';
  if (!words.some((w) => touches(w, script))) return '';
  return HEREDOC_WRITER.test(name) && text.includes('<<') ? AUTHORED : MAY_WRITE;
}

const AUTHORED = 'authored';
const MAY_WRITE = 'may-write';

/** '' when no earlier segment touches the script, 'authored' when only heredoc-fed cat or tee does, else 'may-write'. */
export function writtenEarlier(script, ctx) {
  const parts = [...(ctx.parts || [])].slice(0, ctx.at ?? 0);
  const found = parts.map((part) => touch(part.text, slashed(script), ctx));
  return found.includes(MAY_WRITE) ? MAY_WRITE : found.includes(AUTHORED) ? AUTHORED : '';
}
