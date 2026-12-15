// A kit script run from the published runtime that writes only the kit's own store (hand-write-detect, KIT-T1935).
// `node ~/.claude/claude-kit-runtime/current/scripts/model-refresh.mjs` cannot write a project's source file, so a
// file another writer changed in the project's tree meanwhile is that writer's, never the call's. A name alone proves
// nothing (any project can hold a `model-refresh.mjs`): the script must resolve, symlinks and junctions followed, to
// exactly `<runtime>/<published copy>/scripts/<name>`; a sibling folder beside the runtime, a deeper path or a
// different layout is no kit script.
//
//   KIT_STORE_SCRIPT                      -> the runtime scripts that write the kit store only
//   isKitRuntimeScript(word, cwd, env?)   -> true when `word` (a node script path as written, relative to `cwd`) is one of them

import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, relative, resolve, sep } from 'node:path';
import { SEALED_COPY_NAME, runtimeRoot } from '../../scripts/runtime-path.mjs';
import { realPath } from './lands-outside-repo.mjs';
import { toPath } from './shell-segments.mjs';

export const KIT_STORE_SCRIPT = /^(?:model-refresh|job-capability|t|cap|rem|q|asked|code-graph|gate-strictness|index-tickets|triage)\.mjs$/i;
const SCRIPTS_DIR = 'scripts';
const CURRENT_COPY = 'current';
const HOME_PREFIX = /^(?:~|\$HOME|\$\{HOME\})(?=[\\/]|$)/;
const UNRESOLVED = /[$`*?%{}]/;

export function isKitRuntimeScript(word, cwd, env = process.env) {
  const written = String(word || '').replace(HOME_PREFIX, () => env.HOME || homedir());
  if (!written || UNRESOLVED.test(written) || !KIT_STORE_SCRIPT.test(basename(written))) return false;
  const file = resolve(cwd, toPath(written));
  if (basename(dirname(file)) !== SCRIPTS_DIR || !existsSync(file)) return false;
  const [copy, folder, name, ...deeper] = relative(realPath(runtimeRoot(env)), realPath(file)).split(sep);
  return !deeper.length && Boolean(name) && folder === SCRIPTS_DIR && KIT_STORE_SCRIPT.test(name)
    && (SEALED_COPY_NAME.test(copy) || copy === CURRENT_COPY);
}
