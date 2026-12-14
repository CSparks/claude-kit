// A kit script run from the published runtime that writes only the kit's own store (hand-write-detect, KIT-T1935).
// `node ~/.claude/claude-kit-runtime/current/scripts/model-refresh.mjs` cannot write a project's source file, so a
// file another writer changed in the project's tree meanwhile is that writer's, never the call's. A name alone proves
// nothing (any project can hold a `model-refresh.mjs`): the script must resolve, symlinks and junctions followed,
// into `<runtime>/<published copy>/scripts/`.
//
//   KIT_STORE_SCRIPT                      -> the runtime scripts that write the kit store only
//   isKitRuntimeScript(word, cwd, env?)   -> true when `word` (a node script path as written, relative to `cwd`) is one of them

import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join, resolve, sep } from 'node:path';
import { runtimeRoot } from '../../scripts/runtime-path.mjs';
import { realPath } from './lands-outside-repo.mjs';
import { toPath } from './shell-segments.mjs';

export const KIT_STORE_SCRIPT = /^(?:model-refresh|job-capability)\.mjs$/i;
const SCRIPTS_DIR = 'scripts';
const HOME_PREFIX = /^(?:~|\$HOME|\$\{HOME\})(?=[\\/]|$)/;
const UNRESOLVED = /[$`*?%]/;
const lower = (path) => (process.platform === 'win32' ? path.toLowerCase() : path);

export function isKitRuntimeScript(word, cwd, env = process.env) {
  const written = String(word || '').replace(HOME_PREFIX, () => env.HOME || homedir());
  if (!written || UNRESOLVED.test(written) || !KIT_STORE_SCRIPT.test(basename(written))) return false;
  const file = resolve(cwd, toPath(written));
  if (basename(dirname(file)) !== SCRIPTS_DIR || !existsSync(file)) return false;
  const inside = lower(realPath(file));
  const runtime = lower(join(realPath(runtimeRoot(env)), sep));
  return inside.startsWith(runtime) && basename(dirname(inside)) === SCRIPTS_DIR;
}
