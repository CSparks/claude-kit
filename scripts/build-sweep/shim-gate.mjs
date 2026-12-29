// shim-gate.mjs — what the build shim does so that a build never fills a drive (KIT-D214, KIT-T2267; called by broker/build-run.mjs).
//
//   profileFolderOf({ args, targetDir, cwd })  -> the profile folder the build writes into: its drive is the one that fills up
//   beforeBuild(build) -> text | null   the refusal to print instead of building. Under the floor it clears that drive's least
//                                       recently used output first, for at most CLEAR_MS, and refuses only if that was not enough.
//                                       Under limitsFor().startFree it starts a clearing beside the build and does not wait
//   whileBuilding(build) -> { poll() -> text | null }   under startFree it starts a clearing beside the build; below limitsFor().stopAt
//                                       it returns the reason to stop the build, because a full drive fails every program on it
//   afterBuild(build)                   measures the folder and applies the limits in a process of its own; never waits for it
//     build = { args, targetDir, cwd }
//
// While the limits are only reported, the first two print one warning and never clear, refuse or stop. A fault in here never stops
// a build: it prints one line and the build goes on. A test's private build budget without a private ledger turns all of it off.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { constants, setPriority } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { driveOf } from './drives.mjs';
import { gb } from './receipt.mjs';
import { excludedRoots, scanRoots } from './roots.mjs';
import { within } from './guard.mjs';
import { ENFORCE, limitsFor, readStorageConfig } from './storage-config.mjs';

const SCRIPT = resolve(dirname(fileURLToPath(import.meta.url)), '..', 'build-sweep.mjs');
const MS_PER_SECOND = 1000;
const CLEAR_MS = 60 * MS_PER_SECOND;
const CLEAR_AGAIN_MS = 300 * MS_PER_SECOND;
const PREFIX = '[build-storage]';

const valueOf = (args, flag) => {
  const at = args.findIndex((a) => a === flag || a.startsWith(`${flag}=`));
  if (at < 0) return '';
  return args[at] === flag ? args[at + 1] || '' : args[at].slice(flag.length + 1);
};

export function profileFolderOf({ args = [], targetDir, cwd }) {
  const end = args.indexOf('--');
  const own = end < 0 ? args : args.slice(0, end);
  const named = valueOf(own, '--profile');
  const release = own.includes('--release') || own.includes('-r');
  const profile = release ? 'release' : !named || named === 'dev' || named === 'test' ? 'debug' : named === 'bench' ? 'release' : named;
  return join(targetDir || join(cwd, 'target'), valueOf(own, '--target'), profile);
}

const isOff = (cwd, env = process.env) => Boolean(env.CLAUDE_KIT_BUILD_SLOT_DIR && !env.CLAUDE_KIT_SWEEP_HOME) || excludedRoots().some((r) => within(cwd, r));
const say = (text) => process.stderr.write(`${PREFIX} ${text}\n`);

function guarded(fallback, what) {
  try {
    return what();
  } catch (e) {
    say(`the storage check failed, the build goes on: ${e.message}`);
    return fallback;
  }
}

function room(build) {
  const cfg = readStorageConfig();
  const drive = driveOf(profileFolderOf(build));
  return drive && { drive, enforcing: cfg.mode === ENFORCE, ...limitsFor(drive, cfg) };
}

const shortOf = ({ drive, floor }) => `drive ${drive.id} has ${gb(drive.free)} GB free, under its floor of ${gb(floor)} GB`;

async function holding(id) {
  const { driveStatus, outputLine } = await import('./status.mjs');
  const status = driveStatus().find((d) => d.id === id);
  if (!status) return 'no build output is measured on it';
  return `build output there: ${outputLine(status)}; everything else: ${gb(Math.max(0, status.total - status.free - status.output))} GB`;
}

async function clearThenJudge(build) {
  const { sweep } = await import('./sweep.mjs');
  const before = room(build);
  say(`${shortOf(before)}; clearing the least recently used build output first`);
  await sweep({ roots: scanRoots(), excluded: excludedRoots(), trigger: 'before-build', idle: false, drive: before.drive.id, deadlineMs: CLEAR_MS });
  const now = room(build);
  return now.drive.free < now.floor ? `not started: ${shortOf(now)} after clearing old build output. ${await holding(now.drive.id)}` : null;
}

export async function beforeBuild(build, { start = startSweep } = {}) {
  try {
    if (isOff(build.cwd)) return null;
    const at = room(build);
    if (!at || at.drive.free >= at.startFree) return null;
    if (at.drive.free >= at.floor) {
      if (at.enforcing) start(['--check']);
      return null;
    }
    if (at.enforcing) return await clearThenJudge(build);
    say(`warning: ${shortOf(at)}. ${await holding(at.drive.id)}`);
  } catch (e) {
    say(`the storage check failed, the build goes on: ${e.message}`);
  }
  return null;
}

function startSweep(args) {
  const child = spawn(process.execPath, [SCRIPT, ...args], { detached: true, stdio: 'ignore', windowsHide: true });
  child.on('error', () => {});
  child.unref();
  setPriority(child.pid, constants.priority.PRIORITY_BELOW_NORMAL);
}

export function whileBuilding(build, { start = startSweep, now = Date.now } = {}) {
  const off = guarded(true, () => isOff(build.cwd));
  let cleared = -Infinity;
  let warned = false;
  let broken = false;
  const look = () => {
    const at = room(build);
    if (!at || at.drive.free >= (at.enforcing ? at.startFree : at.floor)) return null;
    if (!at.enforcing) {
      if (!warned) say(`warning: ${shortOf(at)} while this build runs`);
      warned = true;
      return null;
    }
    if (at.drive.free < at.stopAt) return `stopped the build: drive ${at.drive.id} has only ${gb(at.drive.free)} GB free, and a full drive fails every program on it`;
    if (now() - cleared >= CLEAR_AGAIN_MS) {
      cleared = now();
      start(['--check']);
    }
    return null;
  };
  return {
    poll() {
      if (off || broken) return null;
      try {
        return look();
      } catch (e) {
        broken = true;
        say(`the storage check failed, the build goes on: ${e.message}`);
        return null;
      }
    },
  };
}

export function afterBuild(build, { start = startSweep } = {}) {
  guarded(null, () => {
    if (!isOff(build.cwd) && existsSync(profileFolderOf(build))) start(['--after-build', build.targetDir || join(build.cwd, 'target')]);
  });
}
