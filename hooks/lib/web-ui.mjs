// web-ui — the hook-side half of the kit web UI that runs whenever a Claude session or agent runs (KIT-D185, KIT-T291).
// One server per machine (server/index.mjs) on 127.0.0.1; any hook may call ensureUp, which never waits for it and never throws.
// The server writes its lease when it listens and ends itself after IDLE_MS with no hook or request touching `active`.
//
//   webDir(home?)                        -> `<claude home>/claude-kit-web`
//   serverFile()                         -> the server entry to start (the published runtime's when there is one)
//   hasBuiltPage(root) / isPagePublished() -> that kit folder, or the published copy in use, brings the page the Rust hook service serves
//   DEFAULT_PORT                         -> the known address's port
//   touchActive(dir)                     -> a hook or request ran: the server stays up
//   readLease(dir) / liveLease(dir)      -> { pid, port, root, startedAt }; live = the process still exists
//   webUrl(dir, path?)                   -> the server's address (its lease port, else the default port)
//   pidAlive(pid)                        -> true while that process exists
//   takeLock(dir, name, now?, staleMs?) / releaseLock(dir, name) -> a lock file one caller at a time holds; a stale one is taken over
//   ensureUp({ dir, serverFile })        -> 'running' | 'started' | 'busy' | 'failed': starts the server when there is no live lease
//   addressTold(dir) / markAddressTold(dir) -> Chris has been told the address once

import { existsSync, mkdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { unmarked } from './under-test.mjs';

export const DEFAULT_PORT = 4319;
export const HOST = '127.0.0.1';
const DIR_NAME = 'claude-kit-web';
const ACTIVE = 'active';
const LEASE = 'server.json';
const STARTING = 'starting.lock';
const TOLD = 'address-told';
const START_LOCK_MS = 20 * 1000;

const claudeHome = () => process.env.CLAUDE_HOME || join(homedir(), '.claude');
export const webDir = (home = claudeHome()) => join(home, DIR_NAME);

const published = () => join(process.env.CLAUDE_KIT_RUNTIME || join(claudeHome(), 'claude-kit-runtime'), 'current');

/** The server entry to start: the published runtime's when there is one (a checkout never holds the machine's port), else this tree's. */
export function serverFile() {
  const file = join(published(), 'server', 'index.mjs');
  return existsSync(file) ? file : join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'server', 'index.mjs');
}

export const hasBuiltPage = (root) => existsSync(join(root, 'web-page', 'index.html'));

export const isPagePublished = () => hasBuiltPage(published());

function touch(file) {
  const now = new Date();
  try {
    utimesSync(file, now, now);
  } catch {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, '');
  }
}

export const touchActive = (dir) => touch(join(dir, ACTIVE));

export function activeAgeMs(dir, now = Date.now()) {
  try {
    return now - statSync(join(dir, ACTIVE)).mtimeMs;
  } catch {
    return Infinity;
  }
}

export function readLease(dir) {
  try {
    const lease = JSON.parse(readFileSync(join(dir, LEASE), 'utf8'));
    return Number.isInteger(lease.pid) && Number.isInteger(lease.port) ? lease : null;
  } catch {
    return null;
  }
}

export function pidAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === 'EPERM';
  }
}

export function liveLease(dir) {
  const lease = readLease(dir);
  return lease && pidAlive(lease.pid) ? lease : null;
}

export const webUrl = (dir, path = '/') => `http://${HOST}:${readLease(dir)?.port ?? DEFAULT_PORT}${path}`;

/** Takes the lock file `name` under `dir` unless a holder younger than `staleMs` has it; true when this caller holds it. */
export function takeLock(dir, name, now = Date.now(), staleMs = START_LOCK_MS) {
  const lock = join(dir, name);
  try {
    writeFileSync(lock, String(process.pid), { flag: 'wx' });
    return true;
  } catch {
    try {
      if (now - statSync(lock).mtimeMs < staleMs) return false;
      rmSync(lock, { force: true });
      writeFileSync(lock, String(process.pid), { flag: 'wx' });
      return true;
    } catch {
      return false;
    }
  }
}

export const releaseLock = (dir, name) => rmSync(join(dir, name), { force: true });

const takeStartLock = (dir, now) => takeLock(dir, STARTING, now);

export const releaseStartLock = (dir) => releaseLock(dir, STARTING);

/** Starts the server detached and hidden unless a live lease exists; two callers at once start one (the lock, then the port). */
export function ensureUp({ dir, serverFile, now = Date.now() }) {
  try {
    mkdirSync(dir, { recursive: true });
    touchActive(dir);
    if (liveLease(dir)) return 'running';
    if (!existsSync(serverFile)) return 'failed';
    if (!takeStartLock(dir, now)) return 'busy';
    const child = spawn(process.execPath, [serverFile], { cwd: dir, detached: true, stdio: 'ignore', windowsHide: true, env: unmarked(process.env) });
    child.on('error', () => releaseStartLock(dir));
    child.unref();
    return 'started';
  } catch {
    return 'failed';
  }
}

export const addressTold = (dir) => existsSync(join(dir, TOLD));

export function markAddressTold(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, TOLD), new Date().toISOString());
}
