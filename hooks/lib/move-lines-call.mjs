// A shell segment that runs the kit's move-lines verb, judged by the files it names (KIT-T1159).
//
//   moveLinesCall(text, cwd) -> null | { problem, paths }
//     null     no segment word is named move-lines: the segment is no call
//     problem  '' when the call is the kit verb and its arguments pass move-lines/guard.mjs, else the reason; the gates treat
//              the call as a kit verb only then. The kit verb is the bare command `move-lines` (or `move-lines.mjs`), or
//              `node <script>` where the script is a move-lines.mjs sitting beside move-lines/plan.mjs; a program or script of
//              that name anywhere else is a scratch copy and never the verb.
//     paths    the source and every destination the call names, absolute ([] when the arguments could not be read)
//   moveLinesArgs(command, { start, shell }) -> [{ source, specs, append, dryRun, removeEmpty }]
//     the parsed calls of a command whose every segment is the kit verb or a `cd`, else []. The guard is not asked: it
//     answers for the tree as it is, and a finished move may have removed its source.

import { existsSync, realpathSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { parseMoveLinesArgs } from '../../scripts/move-lines/args.mjs';
import { moveLinesProblem } from '../../scripts/move-lines/guard.mjs';
import { commandName, fromCommandWord } from './command-lead.mjs';
import { nodeScriptName } from './node-args.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { segments, shellArgs, toPath } from './shell-segments.mjs';

const CD = /^(?:cd|pushd|Set-Location)$/i;
const VERB = /^move-lines(?:\.mjs)?$/i;
const SCRIPT = 'move-lines.mjs';
const PLAN_SIBLING = join('move-lines', 'plan.mjs');
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const NOT_THE_VERB = 'this is not the kit verb: run the bare command move-lines';

const PATH_SEPARATOR = /[\\/]/;
const nameOf = (word) => basename(word).replace(/\.(?:exe|cmd|bat)$/i, '');

function isKitScript(path, cwd) {
  try {
    const real = realpathSync.native(resolve(cwd, toPath(path)));
    return basename(real) === SCRIPT && existsSync(join(dirname(real), PLAN_SIBLING));
  } catch { return false; }
}

// { args } for the kit verb, { impostor } for something named like it, null for any other command.
function readCall(words, cwd) {
  if (VERB.test(nameOf(words[0]))) return PATH_SEPARATOR.test(words[0]) ? { impostor: true } : { args: words.slice(1) };
  if (!/^node$/i.test(nameOf(words[0])) || nodeScriptName(words.slice(1)).toLowerCase() !== SCRIPT) return null;
  const at = words.findIndex((w, i) => i > 0 && nameOf(w).toLowerCase() === SCRIPT);
  return at > 0 && isKitScript(words[at], cwd) ? { args: words.slice(at + 1) } : { impostor: true };
}

function segmentCall(text, cwd) {
  const words = shellArgs(text);
  while (words.length && ENV_ASSIGN.test(words[0])) words.shift();
  return words.length ? readCall(words, cwd) : null;
}

export function moveLinesArgs(command, { start = process.cwd(), shell = '' } = {}) {
  const text = String(command || '');
  const parts = segments(text, { shell });
  if (parts.ambiguous) return [];
  const calls = [];
  for (const [upto, part] of parts.entries()) {
    const lead = fromCommandWord(part.text);
    if (CD.test(commandName(shellArgs(lead)[0] || ''))) continue;
    const cwd = commandCwd(text, start, { upto, shell });
    const call = segmentCall(lead, cwd);
    if (!call || call.impostor) return [];
    try { calls.push(parseMoveLinesArgs(call.args, cwd)); } catch { return []; }
  }
  return calls;
}

export function moveLinesCall(text, cwd = process.cwd()) {
  const call = segmentCall(text, cwd);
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
