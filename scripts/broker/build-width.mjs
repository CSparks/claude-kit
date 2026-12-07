// build-width.mjs — how many cores a build asks for (KIT-T1789). A build used to ask for the whole width of its cargo config
// (24 in rapid-game, 32 in a demo), so one check of one small crate took the machine's budget and every other build queued.
// A build of a few crates in a folder that already holds compiled dependencies can use about as many cores as it has crates,
// so it asks for that (SMALL_MIN to SMALL_MAX) and the rest of the budget stays free for builds of other folders. A cold folder
// (a full dependency build ahead), a build of many crates and a build whose scope is unknown keep the full request. The switch
// `full` (env CLAUDE_KIT_BUILD_WIDTH or "width" in the budget config) restores the old behaviour everywhere: full width, no
// folder-lock wait, no shrink of a compiling hold.
//
//   widthMode(env?, cfg?)                          -> 'scope' | 'full'
//   targetIsCold(targetDir)                        -> true when the folder holds no compiled dependencies yet
//   widthFor({ requested, crates, cold, mode, explicit? }) -> cores to ask for, never above `requested`; an explicit
//                                                  `-j N` on the command line is honoured as written
//   targetDirOf(args, env, metaTarget)             -> the target folder a cargo command line writes to

import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { MIN_ELASTIC_GRANT } from './build-grant.mjs';
import { readBudgetConfig } from './build-budget.mjs';

export const WIDTH_ENV = 'CLAUDE_KIT_BUILD_WIDTH';
export const FEW_CRATES = 8;
export const SMALL_MIN = MIN_ELASTIC_GRANT;
export const SMALL_MAX = 6;
const PROFILES = ['debug', 'release'];

export function widthMode(env = process.env, cfg = readBudgetConfig()) {
  const named = String(env[WIDTH_ENV] || '').toLowerCase();
  if (named === 'full' || named === 'scope') return named;
  return cfg.width;
}

export function targetIsCold(targetDir) {
  if (!targetDir) return true;
  return !PROFILES.some((profile) => existsSync(join(targetDir, profile, 'deps')));
}

export function widthFor({ requested, crates, cold, mode, explicit = false }) {
  if (explicit || mode === 'full' || cold || !(crates > 0) || crates > FEW_CRATES) return requested;
  return Math.min(requested, Math.min(SMALL_MAX, Math.max(SMALL_MIN, crates)));
}

export function targetDirOf(args, env, metaTarget, cwd) {
  const list = args.map(String);
  const end = list.indexOf('--');
  const own = end === -1 ? list : list.slice(0, end);
  for (let i = 0; i < own.length; i += 1) {
    if (own[i] === '--target-dir') return resolve(cwd, own[i + 1] || '');
    if (own[i].startsWith('--target-dir=')) return resolve(cwd, own[i].slice('--target-dir='.length));
  }
  if (env.CARGO_TARGET_DIR) return resolve(cwd, env.CARGO_TARGET_DIR);
  return metaTarget || '';
}
