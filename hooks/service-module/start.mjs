#!/usr/bin/env node
// Starts the hook service of the published kit in the background, unless one answers. The program leaves at once when a
// service runs. Exits 1 with the reason when there is none to start.

import { spawnSync } from 'node:child_process';
import { existsSync, realpathSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const PROGRAM = process.platform === 'win32' ? 'hook-service.exe' : 'hook-service';
const START_WAIT_MS = 20_000;
const OWN_ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** The kit folder that serves, as compat-run.mjs picks it: the published copy, or this one while the working tree is live. */
export function kitRoot(env = process.env) {
  if (env.CLAUDE_KIT_LIVE === '1') return OWN_ROOT;
  const home = env.CLAUDE_HOME || join(homedir(), '.claude');
  const current = join(env.CLAUDE_KIT_RUNTIME || join(home, 'claude-kit-runtime'), 'current');
  return existsSync(join(current, 'bin', PROGRAM)) ? realpathSync(current) : OWN_ROOT;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const root = kitRoot();
  const program = process.env.CLAUDE_KIT_HOOK_SERVICE_PROGRAM || join(root, 'bin', PROGRAM);
  const done = spawnSync(program, ['--root', root, '--start'], { encoding: 'utf8', timeout: START_WAIT_MS, windowsHide: true });
  if (done.status !== 0) {
    process.stderr.write(done.stderr || `${program} did not start: ${done.error?.message ?? done.status}\n`);
    process.exitCode = 1;
  }
}
