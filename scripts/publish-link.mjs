// publish-link.mjs — moves the link <runtime>/current to another published copy, in one step: whoever goes through it
// meanwhile is in the one copy or the other (KIT-T2283).
//
//   pointCurrent(runtimeRoot, sha)    throws, the link leading where it did, when there is no such copy
//
// Node cannot replace a Windows junction in one step, so the program of a published copy does it
// (rust/crates/hook-service/src/current.rs). Only between copies from before that program is the link gone for a moment.

import { spawnSync } from 'node:child_process';
import { existsSync, realpathSync, renameSync, rmSync, symlinkSync } from 'node:fs';
import { join } from 'node:path';

import { CHILD_OPTIONS } from './runtime-publish-guard.mjs';

const IS_WINDOWS = process.platform === 'win32';
const LINK_TYPE = IS_WINDOWS ? 'junction' : 'dir';
const LIMIT_MS = 30_000;
/** Somebody else may make the link while it is gone (the service puts a lost one back), or hold it for a moment. */
const MOST_TRIES = 5;
/** The program of a published copy that moves the link. */
export const CLIENT = IS_WINDOWS ? 'kit-hook.exe' : 'kit-hook';

export const link = (target, path) => symlinkSync(target, path, LINK_TYPE);

/** The native call gives a Windows short name in full, as the program does. */
const leadsTo = (path) => { try { return realpathSync.native(path); } catch { return ''; } };

function moveByProgram(copy, current) {
  const program = [copy, leadsTo(current)].filter(Boolean).map((dir) => join(dir, 'bin', CLIENT)).find((file) => existsSync(file));
  if (program) spawnSync(program, ['--publish', copy], { timeout: LIMIT_MS, ...CHILD_OPTIONS });
  return leadsTo(current) === leadsTo(copy);
}

function moveInTwoSteps(copy, current) {
  const fresh = `${current}.${process.pid}`;
  const before = leadsTo(current);
  for (let left = MOST_TRIES; ; left -= 1) {
    try {
      rmSync(fresh, { recursive: true, force: true });
      link(copy, fresh);
      if (IS_WINDOWS) rmSync(current, { recursive: true, force: true }); // removes the link only, never its target
      renameSync(fresh, current);
      return;
    } catch (error) {
      if (left > 1) continue;
      rmSync(fresh, { recursive: true, force: true });
      if (before && !existsSync(current)) link(before, current);
      throw error;
    }
  }
}

export function pointCurrent(runtimeRoot, sha) {
  const copy = join(runtimeRoot, sha);
  if (!existsSync(copy)) throw new Error(`there is no published copy ${sha}; \`current\` is unchanged`);
  const current = join(runtimeRoot, 'current');
  if (!IS_WINDOWS || !moveByProgram(copy, current)) moveInTwoSteps(copy, current);
}
