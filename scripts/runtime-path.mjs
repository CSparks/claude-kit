// runtime-path.mjs — where the sealed, tested kit copy lives (KIT-T450, KIT-D0xx).
//
// `npm run publish:runtime` exports the committed tree to <runtime>/<sha>/ and repoints
// <runtime>/current. Sessions run the kit from `current`, never from a writer's checkout.
//
//   runtimeRoot(env)    -> the runtime directory (CLAUDE_KIT_RUNTIME, else <CLAUDE_HOME|~/.claude>/claude-kit-runtime)
//   runtimeCurrent(env) -> <runtime>/current when a published copy is there, else ''

import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve, sep } from 'node:path';

const PROBE = join('scripts', 'q.mjs');
/** The folder name of a published copy: the short or full commit sha it was exported from. */
export const SEALED_COPY_NAME = /^[0-9a-f]{7,40}$/;

export function runtimeRoot(env = process.env) {
  return env.CLAUDE_KIT_RUNTIME || join(env.CLAUDE_HOME || join(homedir(), '.claude'), 'claude-kit-runtime');
}

export function runtimeCurrent(env = process.env) {
  const current = join(runtimeRoot(env), 'current');
  return existsSync(join(current, PROBE)) ? current : '';
}

/** True when `dir` lies in a published `<runtime>/<sha>/` copy: its `.ai` is a snapshot, never a live store. Scratch dirs (`.verify-*`) are not sealed copies. */
export function isSealedRuntime(dir, env = process.env) {
  const base = resolve(runtimeRoot(env)).toLowerCase() + sep;
  const here = resolve(dir).toLowerCase();
  return here.startsWith(base) && SEALED_COPY_NAME.test(here.slice(base.length).split(sep)[0]);
}
