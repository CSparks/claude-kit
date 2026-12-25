#!/usr/bin/env node
// publish-service.mjs — has the hook service of a published copy take over at once, with no gap (KIT-T2283). The running one
// goes on until the new one has proved itself, and stays when it cannot (rust/crates/hook-service/src/start.rs).
//
//   npm run service:restart          # the copy `current` names, without a publish; says which one answers afterwards
//   tellService(root) -> { ok, text }    after `current` moved; '' and no start where no service runs

import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

import { isMain } from './is-main.mjs';
import { runtimeRoot } from './runtime-path.mjs';

const PROGRAM = process.platform === 'win32' ? 'hook-service.exe' : 'hook-service';
/** Above the program's own limit for a swap. */
const LIMIT_MS = 200_000;

const serviceDir = (env) => env.CLAUDE_KIT_HOOK_SERVICE_DIR || join(env.CLAUDE_HOME || join(homedir(), '.claude'), 'claude-kit-hook-service');

/** Puts a service of the kit folder `root` in the place of the running one. */
export function restartService(root, env = process.env) {
  const program = join(root, 'bin', PROGRAM);
  if (!existsSync(program)) return { ok: false, text: `${root} holds no hook service; a running one goes on` };
  const ran = spawnSync(program, ['--root', root, '--restart'], { env, encoding: 'utf8', timeout: LIMIT_MS, windowsHide: true });
  const text = `${ran.stdout ?? ''}${ran.stderr ?? ''}`.trim() || ran.error?.message || `${program} ended with ${ran.status}`;
  return { ok: ran.status === 0, text };
}

export function tellService(root, env = process.env) {
  return existsSync(join(serviceDir(env), 'service.json')) ? restartService(root, env) : { ok: true, text: '' };
}

/** Prints what a restart came to; the exit code tells a refusal. */
export function report({ ok, text }) {
  if (text) (ok ? process.stdout : process.stderr).write(`${text}\n`);
  if (!ok) process.exitCode = 1;
}

if (isMain(import.meta.url)) report(restartService(join(runtimeRoot(), 'current')));
