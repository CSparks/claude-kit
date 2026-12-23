// kit-led.mjs — whether a shell segment runs a kit verb (`q`, `cap`, `t`, `node <kit script>`), whose quoted arguments and flag
// values (`--path src/a.rs`) are data for the write scan, never a write target.
//
//   KIT_TOOL      the kit verbs, as the bare word typed (the shim on PATH): never a path, never a script name
//   kitLed(segment, cwd) -> boolean
//     True for `q ...` or `node [flags] <kit script> ...` (a script of the published runtime, by its resolved path, never a file
//     of the project that shares its name), never `node -e <code>` whatever the code names. A compound keyword,
//     `{`, `(` or env assignment before the verb is skipped (command-lead.mjs). A node script named by a bare variable
//     (`node "$Q" code x`, the kit's script held in a variable) counts, since the gate cannot read what the variable holds.
//     `move-lines` counts only when its arguments pass the move-lines guard from `cwd` (move-lines-call.mjs, KIT-T1159).

import { commandName, fromCommandWord } from './command-lead.mjs';
import { moveLinesCall } from './move-lines-call.mjs';
import { isKitRuntimeScript } from './kit-runtime-script.mjs';
import { nodeScriptPath } from './node-args.mjs';
import { ownQCall } from './own-q-call.mjs';
import { shellArgs } from './shell-segments.mjs';

export const KIT_TOOL = /^(?:t|cap|rem|q|asked|code-graph|gate-strictness)$/i;
const PATH_SEPARATOR = /[\\/]/;
const SCRIPT_VARIABLE = /^\$\{?\w+\}?$/;
const NODE = /^node$/i;

// `r=$(t q x)`: the first word opens a substitution whose command is not the segment's command word.
const OPEN_SUBSTITUTION_ASSIGNMENT = /^\s*[A-Za-z_]\w*=(?:[^\s"'`$]|\$(?!\())*(?:\$\([^\s)]*|`[^\s`]*)(?=\s|$)/;

export function kitLed(segment, cwd = process.cwd()) {
  if (OPEN_SUBSTITUTION_ASSIGNMENT.test(segment)) return false;
  const text = fromCommandWord(segment);
  const move = moveLinesCall(text, cwd);
  if (move) return !move.problem;
  const args = shellArgs(text);
  if (!args.length) return false;
  const leader = commandName(args[0]);
  const script = NODE.test(leader) ? nodeScriptPath(args.slice(1)) : '';
  if (script) return SCRIPT_VARIABLE.test(script) || isKitRuntimeScript(script, cwd) || ownQCall(text, script, cwd);
  return !PATH_SEPARATOR.test(args[0]) && KIT_TOOL.test(leader);
}
