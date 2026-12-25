// read-only-line.mjs — a shell line that provably writes nothing, judged piece by piece (KIT-T2031). The hand-write check that
// ends at its time limit refuses a call it could not compare; a line of readers (a pipeline through `xargs sha256sum`, a `find`
// that only prints) cannot have written a file, and refusing it only because the machine was slow is a false block.
//
//   readOnlyLine(command, { root, shell }) -> true when every piece of the line, cut on every operator with quoting ignored, is
//     a command isInertCommand accepts, an `xargs` whose own command is one, or a `find` with no write predicate; and no
//     redirect other than fd duplication or the null device stands in the line (any other redirect is left to isInertCommand)
//
// Fail-closed: an unknown program, a script, `node -e`, a copy, a `find -exec`, an `xargs rm` or a redirect makes it false.

import { isInertCommand } from '../../lib/inert-command.mjs';
import { shellArgs, blindSegments } from '../../lib/shell-segments.mjs';
import { HARMLESS_REDIRECT } from '../../lib/shell-write-scan.mjs';

const XARGS = /^xargs$/i;
const FIND = /^find$/i;
const XARGS_VALUE_FLAGS = new Set(['-I', '-n', '-P', '-L', '-d', '-E', '-s', '-a', '-i', '-l', '-e']);
const FIND_WRITES = /^-(?:exec|execdir|ok|okdir|delete|fprint|fprint0|fprintf|fls)$/;
const REDIRECT = />/;

const leaderName = (word) => String(word).replace(/.*[\\/]/, '').replace(/\.(?:exe|bat|cmd)$/i, '');

/** The words of the command an `xargs` runs: its flags, and the value of each flag that takes one, dropped. */
function xargsCommand(words) {
  let at = 1;
  while (at < words.length && words[at].startsWith('-')) at += XARGS_VALUE_FLAGS.has(words[at]) && !words[at + 1]?.startsWith('-') ? 2 : 1;
  return words.slice(at);
}

function pieceReadOnly(piece, options) {
  const words = shellArgs(piece);
  if (!words.length) return true;
  if (XARGS.test(leaderName(words[0]))) {
    const inner = xargsCommand(words);
    const text = inner.join(' ');
    return inner.length > 0 && !REDIRECT.test(text.replace(HARMLESS_REDIRECT, ' ')) && isInertCommand(text, options);
  }
  if (FIND.test(leaderName(words[0]))) return !words.some((word) => FIND_WRITES.test(word));
  return isInertCommand(piece, options);
}

export function readOnlyLine(command, options) {
  if (options.shell === 'powershell') return false;
  const text = String(command || '');
  if (REDIRECT.test(text.replace(HARMLESS_REDIRECT, ' '))) return false;
  const pieces = blindSegments(text).map((piece) => piece.text.trim()).filter(Boolean);
  return pieces.length > 0 && pieces.every((piece) => pieceReadOnly(piece, options));
}
