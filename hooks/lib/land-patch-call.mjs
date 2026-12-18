// A shell call that runs the kit's land-patch verb (KIT-T2069): the verb lands backed-up content whose sha256 its manifest vouches
// for and credits what it wrote to the write ledger (landing-record.mjs), so the hand-write check takes no tree snapshot for a
// call made of the verb and calls that cannot write; a snapshot of a big framework checkout walks every untracked file.
//
//   landPatchCall(text, cwd) -> boolean
//     True for one segment that is the bare command `land-patch` (or `land-patch.mjs`), or `node <script>` where the script is a
//     land-patch.mjs sitting beside land-patch/args.mjs; a program or script of that name anywhere else (a path before the bare
//     command, a scratch copy) is never the verb. Leading assignments are skipped. A segment with a redirect, a backtick or a
//     substitution is never the verb: those could write a file the verb did not.
//   landingOnly(command, { shell, isInert, cwd }) -> boolean
//     True when the command has a land-patch segment and every segment is one or cannot write (`isInert` judges a segment).

import { existsSync, realpathSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { nodeScriptName } from './node-args.mjs';
import { segments, shellArgs, toPath } from './shell-segments.mjs';

const VERB = /^land-patch(?:\.mjs)?$/i;
const SCRIPT = 'land-patch.mjs';
const ARGS_SIBLING = join('land-patch', 'args.mjs');
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const PATH_SEPARATOR = /[\\/]/;
const WRITES_BEYOND = /[<>`]|\$\(/;
const nameOf = (word) => basename(word).replace(/\.(?:exe|cmd|bat)$/i, '');

function isKitScript(path, cwd) {
  try {
    const real = realpathSync.native(resolve(cwd, toPath(path)));
    return basename(real) === SCRIPT && existsSync(join(dirname(real), ARGS_SIBLING));
  } catch { return false; }
}

export function landPatchCall(text, cwd = process.cwd()) {
  if (WRITES_BEYOND.test(String(text))) return false;
  const words = shellArgs(text);
  while (words.length && ENV_ASSIGN.test(words[0])) words.shift();
  if (!words.length) return false;
  if (VERB.test(nameOf(words[0]))) return !PATH_SEPARATOR.test(words[0]);
  if (!/^node$/i.test(nameOf(words[0])) || nodeScriptName(words.slice(1)).toLowerCase() !== SCRIPT) return false;
  const at = words.findIndex((w, i) => i > 0 && nameOf(w).toLowerCase() === SCRIPT);
  return at > 0 && isKitScript(words[at], cwd);
}

export function landingOnly(command, { shell = '', isInert, cwd = process.cwd() }) {
  const parts = segments(String(command || ''), { shell });
  if (parts.ambiguous) return false;
  const texts = [...parts].map((s) => s.text.trim()).filter(Boolean);
  return texts.some((t) => landPatchCall(t, cwd)) && texts.every((t) => landPatchCall(t, cwd) || isInert(t));
}
