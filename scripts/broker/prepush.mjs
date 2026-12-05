// prepush.mjs — the repo's own pre-push gate, run by the daemon before `git push` (KIT-T482 item 3).
// A long gate inside `git push` outlives the connection git opened first, and the push dies with
// SIGPIPE (exit 141) after "gate green". With a repo's `pre_push: true` the daemon runs the hook
// itself against the landing commit, in the shared build cache; a gate that records its green run
// (rapid-game's rg-gate-green.json) then lets the real push through at once.
//
// `buildEnv(cfg)` → the environment for every broker build or hook: the shared CARGO_TARGET_DIR,
//   CARGO_BUILD_JOBS, NEXTEST_TEST_THREADS when `parallelism.test_threads` is set, and no inherited GIT_* variables.
// `withoutGitEnv()` → process.env without the GIT_* variables a hook run from inside git would inherit.
// `prePushHookArgv({ cwd, remote, dst, local, remoteSha, stdinPath })` → the `git hook run` argv for one branch update, its
//   stdin line written to stdinPath (shared by the landing and by push-gate.mjs).
// `runPrePush(cfg, cwd, remote, branch, logPath)` → { ok, exit, log }. The gate runs beside a beating
//   daemon (run-pulsing.mjs), so a 17-minute gate never reads as a stall (KIT-T493).
//   Every Cargo.lock is put back as found afterwards: the gate's cargo may rewrite one, and the
//   repo's own hook refuses a push from a dirty lock (KIT-T519).

import { writeFileSync, rmSync } from 'node:fs';
import { git, revParse } from './git.mjs';
import { holdLocks } from './locks.mjs';
import { runPulsing } from './run-pulsing.mjs';
import { tail } from './run.mjs';
import { acquireBuildSlot } from './build-slot.mjs';
import { enterBuild } from './build-guard.mjs';
import { heldEnv } from './build-env.mjs';

const ZERO = '0'.repeat(40);

export const withoutGitEnv = () => Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('GIT_')));

export function buildEnv(cfg, granted) {
  const env = withoutGitEnv();
  return { ...env, PYTHONDONTWRITEBYTECODE: '1', CARGO_TARGET_DIR: cfg.targetDir, CARGO_BUILD_JOBS: String(cfg.jobs), ...(cfg.testThreads ? { NEXTEST_TEST_THREADS: String(cfg.testThreads) } : {}), ...(granted ? heldEnv(env, granted) : {}) };
}

/**
 * The `git hook run` argv for the pre-push hook of one update, `local` to `remoteSha` of refs/heads/<dst>, with the
 * hook's stdin line written to `stdinPath`: the same line and arguments the hook gets from the push that follows.
 */
export function prePushHookArgv({ cwd, remote, dst, local, remoteSha, stdinPath }) {
  const url = git(['remote', 'get-url', remote], cwd).out || remote;
  writeFileSync(stdinPath, `refs/heads/${dst} ${local} refs/heads/${dst} ${remoteSha || ZERO}\n`);
  return ['git', 'hook', 'run', '--ignore-missing', `--to-stdin=${stdinPath}`, 'pre-push', '--', remote, url];
}

export function runPrePush(cfg, cwd, remote, branch, logPath) {
  const stdin = `${logPath}.stdin`;
  const argv = prePushHookArgv({ cwd, remote, dst: branch, local: revParse(cwd, 'HEAD'), remoteSha: revParse(cwd, `${remote}/${branch}`), stdinPath: stdin });
  let exit;
  const slot = acquireBuildSlot('pre-push gate', { jobs: cfg.jobs, label: `pre-push gate ${cwd}`, force: true });
  const guard = enterBuild('pre-push gate', { cwd, targetDir: cfg.targetDir, force: true });
  try {
    exit = holdLocks(cwd, () => runPulsing(argv, { cwd, env: buildEnv(cfg, slot.granted), logPath }).status);
  } finally {
    guard.release();
    slot.release();
    rmSync(stdin, { force: true });
  }
  return { ok: exit === 0, exit, log: tail(logPath) };
}
