// shim-path.mjs — finding the real build tool behind the build shims, and stopping a shim that starts itself (KIT-T1830).
//
//   findReal(tool, env?, ownShimDir?) -> the real tool's path, or null
//   isShimFolder(dir, ownShimDir?)    -> true for any `bin/build-shims` folder (any runtime version or checkout, however spelled)
//   shimDepth(env) / deeper(env) / MAX_DEPTH -> how many shims deep this start is; a start past MAX_DEPTH is refused
//
// A folder is a shim folder by its real path: `runtime/current/bin/build-shims` (a junction) and `runtime/<sha>/bin/build-shims`
// are the same folder, and an older runtime's or a checkout's shims are shims too. The tool is looked for on PATH outside every
// shim folder, then in cargo's own home. The depth mark is the guard that does not depend on any path: every shim start passes
// depth + 1 to its child, so a chain that finds a shim for its tool ends at MAX_DEPTH instead of filling the machine.

import { existsSync, realpathSync } from 'node:fs';
import { delimiter, dirname, join, resolve } from 'node:path';

const WINDOWS = process.platform === 'win32';
const EXTENSIONS = WINDOWS ? ['.exe', '.cmd', '.bat'] : [''];
const SHIM_FOLDER_END = '/bin/build-shims';
const CARGO_HOME_BIN = 'bin';
export const DEPTH_ENV = 'CLAUDE_KIT_SHIM_DEPTH';
export const MAX_DEPTH = 6;

const real = (path) => {
  try { return realpathSync(path); } catch { return resolve(path); }
};
const normal = (path) => real(path).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();

export function isShimFolder(dir, ownShimDir) {
  const folder = normal(dir);
  return folder.endsWith(SHIM_FOLDER_END) || (Boolean(ownShimDir) && folder === normal(ownShimDir));
}

function inFolder(dir, tool, ownShimDir) {
  for (const ext of EXTENSIONS) {
    const file = join(dir, tool + ext);
    if (existsSync(file) && !isShimFolder(dirname(real(file)), ownShimDir)) return file;
  }
  return null;
}

export function findReal(tool, env = process.env, ownShimDir) {
  const pathKey = Object.keys(env).find((k) => k.toLowerCase() === 'path') || 'PATH';
  for (const dir of String(env[pathKey] || '').split(delimiter).filter(Boolean)) {
    if (isShimFolder(dir, ownShimDir)) continue;
    const file = inFolder(dir, tool, ownShimDir);
    if (file) return file;
  }
  const cargoHome = env.CARGO_HOME || (env.USERPROFILE || env.HOME ? join(env.USERPROFILE || env.HOME, '.cargo') : '');
  return cargoHome ? inFolder(join(cargoHome, CARGO_HOME_BIN), tool, ownShimDir) : null;
}

export const shimDepth = (env) => Number(env[DEPTH_ENV]) || 0;

export const deeper = (env) => ({ ...env, [DEPTH_ENV]: String(shimDepth(env) + 1) });
