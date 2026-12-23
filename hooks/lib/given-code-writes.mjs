// given-code-writes — code a line hands node, python or perl by -e or -c, a heredoc or a here-string, refused when it may
// write through a path the check cannot read (KIT-T2182). Script files are not judged here.
//
//   givenWriteTrigger(command, { shell, isSource }) -> '' or why the code may write source
//       A filled-in value refuses only in code that holds a write call: reading code with a shell value in it passes.

import { judged, interpreterName, fromRunner, ownProgram, readsProgram, filledIn, INTERPRETER } from './fed-code-writes.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { segmentsOf } from './inert-spans.mjs';
import { lex } from './shell-lexer.mjs';
import { FS_WRITE } from './shell-write-scan.mjs';
import { tempArgvProven } from './temp-argv-writes.mjs';

const HERE_STRING = '<<<';
const EXPANDS = /\$[\w{(]|`/;

// The code one segment hands its interpreter, each with whether the shell may fill a value into it.
function handedTo(segment, command, heredocs) {
  const words = fromRunner(segment);
  const [lead, ...args] = words;
  if (!lead || !INTERPRETER.test(interpreterName(lead))) return [];
  const name = interpreterName(lead);
  const flag = args.findIndex((arg) => ownProgram(name).test(arg.value));
  if (flag >= 0) {
    const code = args[flag + 1];
    return code ? [{ name, code: code.value, filled: filledIn(code.raw ?? ''), token: code }] : [];
  }
  if (!readsProgram(words)) return [];
  const here = segment.tokens.findIndex((token) => token.op === HERE_STRING);
  const word = here >= 0 ? segment.tokens[here + 1] : null;
  const strung = word?.value === undefined ? [] : [{ name, code: word.value, filled: filledIn(word.raw ?? '') }];
  const from = segment.tokens[0]?.start ?? 0;
  const to = segment.tokens.at(-1)?.end ?? 0;
  const bodies = heredocs.filter((doc) => doc.operator[0] >= from && doc.operator[0] < to)
    .map((doc) => ({ name, code: doc.body, filled: !doc.quoted && EXPANDS.test(doc.body) }));
  return [...strung, ...bodies];
}

export function givenWriteTrigger(command, { shell = '', isSource } = {}) {
  const text = String(command);
  const heredocs = splitHeredocs(text, { shell })?.heredocs ?? [];
  for (const segment of segmentsOf(lex(text, { shell }).tokens)) {
    for (const { name, code, filled, token } of handedTo(segment, text, heredocs)) {
      const proven = token && shell === 'bash' ? tempArgvProven(text, token) : null;
      const why = judged(proven ?? code, name, isSource) ||(filled && FS_WRITE.test(code) ? 'code that writes holds a value the shell fills in' : '');
      if (why) return why.replace(/^fed /, 'given ');
    }
  }
  return '';
}
