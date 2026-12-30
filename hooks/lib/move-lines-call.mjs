// A shell segment that runs the kit's move-lines verb, judged by the files it names (KIT-T1159).
//
//   moveLinesCall(text, cwd) -> null | { problem, paths }
//     null     no segment word is named move-lines: the segment is no call
//     problem  '' when the call is the kit verb and its arguments pass move-lines/guard.mjs, else the reason; the gates treat
//              the call as a kit verb only then. The kit verb is the bare command `move-lines` (or `move-lines.mjs`); a program
//              or script of that name at a path is never the verb.
//     paths    the source and every destination the call names, absolute ([] when the arguments could not be read)

import { basename } from 'node:path';
import { parseMoveLinesArgs } from '../../scripts/move-lines/args.mjs';
import { moveLinesProblem } from '../../scripts/move-lines/guard.mjs';
import { nodeScriptName } from './node-args.mjs';
import { shellArgs } from './shell-segments.mjs';

const VERB = /^move-lines(?:\.mjs)?$/i;
const SCRIPT = 'move-lines.mjs';
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const NOT_THE_VERB = 'this is not the kit verb: run the bare command move-lines';

const PATH_SEPARATOR = /[\\/]/;
const nameOf = (word) => basename(word).replace(/\.(?:exe|cmd|bat)$/i, '');

// { args } for the kit verb, { impostor } for something named like it, null for any other command.
function readCall(words) {
  if (VERB.test(nameOf(words[0]))) return PATH_SEPARATOR.test(words[0]) ? { impostor: true } : { args: words.slice(1) };
  const isNamed = /^node$/i.test(nameOf(words[0])) && nodeScriptName(words.slice(1)).toLowerCase() === SCRIPT;
  return isNamed ? { impostor: true } : null;
}

export function moveLinesCall(text, cwd = process.cwd()) {
  const words = shellArgs(text);
  while (words.length && ENV_ASSIGN.test(words[0])) words.shift();
  const call = words.length ? readCall(words) : null;
  if (!call) return null;
  if (call.impostor) return { problem: NOT_THE_VERB, paths: [] };
  try {
    const { source, specs } = parseMoveLinesArgs(call.args, cwd);
    const dests = specs.map((s) => s.dest);
    return { problem: moveLinesProblem({ source, dests, cwd }), paths: [source, ...dests] };
  } catch (e) {
    return { problem: e.message, paths: [] };
  }
}
