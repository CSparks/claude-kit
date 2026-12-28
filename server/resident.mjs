// resident — the web UI process's lifetime (KIT-D185, KIT-T291): one server per machine, up while any Claude process runs.
//
//   keepAlive(now, state, facts)   -> { stay, noneSince }: the pure rule below
//   startResident({ server, port, dbPath, dir? })  -> writes the lease (pid, port, the cache file it reads), then every CHECK_MS applies the rules below
//
// Rules, every CHECK_MS:
//   - A newer published runtime exists (`current` moved): close, start the server from it, end. The new one binds the port.
//   - A hook or request marked the machine active in the last IDLE_MS: stay, with no process check.
//   - Else a Claude process exists (server/lib/claude-running.mjs): stay.
//   - Else end once no Claude process has been seen for GONE_MS in a row. Sessions left open overnight keep it up.
// The lease (`server.json`) names this process; hooks read it to know a server is up and remove nothing.
// Ending also ends the Vite page server the hooks started (hooks/lib/vite-dev.mjs); a replacement by a newer runtime leaves it up.

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { activeAgeMs, readLease, releaseStartLock, touchActive, webDir } from '../hooks/lib/web-ui.mjs';
import { stopVite } from '../hooks/lib/vite-dev.mjs';
import { unmarked } from '../hooks/lib/under-test.mjs';
import { claudeRunningAsync } from './lib/claude-running.mjs';

const MINUTE_MS = 60 * 1000;
const SHA_DIR = /^[0-9a-f]{7,40}$/;
export const ROOT = realpathSync(join(dirname(fileURLToPath(import.meta.url)), '..'));

const number = (name, fallback) => Number(process.env[name]) || fallback;
export const timing = () => ({ idleMs: number('KIT_WEB_IDLE_MS', 10 * MINUTE_MS), goneMs: number('KIT_WEB_GONE_MS', 10 * MINUTE_MS), checkMs: number('KIT_WEB_CHECK_MS', MINUTE_MS) });

/** The stay-or-end rule: `facts` = { activeAgeMs, claude() } and `state` = { noneSince }. */
export function keepAlive(now, state, facts, { idleMs, goneMs }) {
  if (facts.activeAgeMs < idleMs) return { stay: true, noneSince: 0 };
  if (facts.claude()) return { stay: true, noneSince: 0 };
  const noneSince = state.noneSince || now;
  return { stay: now - noneSince < goneMs, noneSince };
}

/** The runtime folder `current` points at when it is not the one this server runs from, else ''. */
export function newerRuntime(root = ROOT) {
  const runtimeRoot = dirname(root);
  if (!SHA_DIR.test(basename(root)) || !existsSync(join(runtimeRoot, 'current'))) return '';
  try {
    const current = realpathSync(join(runtimeRoot, 'current'));
    return current === root ? '' : current;
  } catch {
    return '';
  }
}

function writeLease(dir, port, dbPath) {
  writeFileSync(join(dir, 'server.json'), JSON.stringify({ pid: process.pid, port, root: ROOT, dbPath, startedAt: new Date().toISOString() }));
}

function removeOwnLease(dir) {
  if (readLease(dir)?.pid === process.pid) rmSync(join(dir, 'server.json'), { force: true });
}

function startSuccessor(root, dir) {
  const child = spawn(process.execPath, [join(root, 'server', 'index.mjs')], { cwd: dir, detached: true, stdio: 'ignore', windowsHide: true, env: { ...unmarked(process.env), KIT_WEB_PREDECESSOR: '1' } });
  child.on('error', () => {});
  child.unref();
}

export function startResident({ server, port, dbPath, dir = webDir() }) {
  const limits = timing();
  const state = { noneSince: 0 };
  mkdirSync(dir, { recursive: true });
  writeLease(dir, port, dbPath);
  releaseStartLock(dir);
  touchActive(dir);
  const leave = (code = 0) => { removeOwnLease(dir); stopVite(dir); process.exit(code); };
  process.on('SIGTERM', () => leave());
  process.on('SIGINT', () => leave());
  process.on('exit', () => removeOwnLease(dir));
  const timer = setInterval(async () => {
    const next = newerRuntime();
    if (next) {
      clearInterval(timer);
      server.close();
      server.closeAllConnections?.();
      removeOwnLease(dir);
      startSuccessor(next, dir);
      process.exit(0);
    }
    const quiet = activeAgeMs(dir) >= limits.idleMs;
    const claude = quiet && await claudeRunningAsync();
    const verdict = keepAlive(Date.now(), state, { activeAgeMs: activeAgeMs(dir), claude: () => claude }, limits);
    state.noneSince = verdict.noneSince;
    if (!verdict.stay) leave();
  }, limits.checkMs);
  return timer;
}
