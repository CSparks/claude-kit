// vite-dev — the page server of the kit web UI: the Vite dev server on 127.0.0.1:5173, run from the live kit checkout so an edit to
// ui/src shows at once (KIT-T1896). The resident server (lib/web-ui.mjs, port 4319) stays the data API behind it; Vite proxies /api.
// One page server per machine: a port that already answers counts as started, whoever started it, and a second start ends quietly
// (`--strictPort`). Only a Vite this module spawned gets a lease, and only that one is ended with the resident.
//
//   VITE_PORT                          -> the page server's port (KIT_VITE_PORT overrides it for a test)
//   kitRepo()                          -> the checkout the maintainer names: CLAUDE_KIT_REPO, else the registry's `claude-kit` entry
//   kitUiDir()                         -> that checkout's ui folder when it is the kit with Vite installed inside its own real path, else ''
//   pageUrl(dir, path?)                -> the address to open: the Vite page, else the resident server's own address
//   ensureVite({ dir, uiDir?, port?, answers?, start?, now? }) -> 'running' | 'started' | 'busy' | 'failed' | 'absent'
//   stopVite(dir)                      -> ends the Vite this module started, when it is still alive
//   portAnswers(port, timeoutMs?)      -> true when something accepts a connection on 127.0.0.1:port

import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import net from 'node:net';
import { isAbsolute, join, relative } from 'node:path';
import { isKitCheckout } from './kit-checkout.mjs';
import { readRegistry } from './registry.mjs';
import { HOST, pidAlive, takeLock, webUrl } from './web-ui.mjs';

const KIT_PROJECT = 'claude-kit';
const DEFAULT_VITE_PORT = 5173;
const LEASE = 'vite.json';
const STARTING = 'vite-starting.lock';
const PROBE_MS = 400;
const VITE_BIN = ['node_modules', 'vite', 'bin', 'vite.js'];

export const vitePort = () => Number(process.env.KIT_VITE_PORT) || DEFAULT_VITE_PORT;

const realPath = (path) => {
  try { return realpathSync.native(path); } catch { return ''; }
};

const within = (root, path) => {
  const rel = path ? relative(root, path) : '..';
  return rel !== '' && !rel.startsWith('..') && !isAbsolute(rel);
};

/** The kit checkout the maintainer names: CLAUDE_KIT_REPO, else the registry entry of the project `claude-kit`. No other project is read. */
export const kitRepo = (env = process.env) => env.CLAUDE_KIT_REPO || readRegistry().projects[KIT_PROJECT] || '';

/** The ui folder of the named kit checkout; '' unless it is the kit (package name), has Vite installed, and its ui folder and Vite binary stay inside its real path. */
export function kitUiDir() {
  const repo = kitRepo();
  if (!repo || !isKitCheckout(repo)) return '';
  const root = realPath(repo);
  const ui = join(repo, 'ui');
  const bin = join(ui, ...VITE_BIN);
  if (!root || !existsSync(join(ui, 'vite.config.ts')) || !existsSync(bin)) return '';
  return within(root, realPath(ui)) && within(root, realPath(bin)) ? ui : '';
}

export function pageUrl(dir, path = '/') {
  return kitUiDir() ? `http://${HOST}:${vitePort()}${path}` : webUrl(dir, path);
}

export function portAnswers(port, timeoutMs = PROBE_MS) {
  return new Promise((resolve) => {
    const socket = net.connect({ host: HOST, port });
    const done = (answered) => { socket.destroy(); resolve(answered); };
    socket.setTimeout(timeoutMs, () => done(false));
    socket.once('connect', () => done(true));
    socket.once('error', () => done(false));
  });
}

/** Starts Vite detached and hidden unless the port answers; two callers at once start one (the lock, then the port). Never throws. */
export async function ensureVite({ dir, uiDir = kitUiDir(), port = vitePort(), answers = portAnswers, start = spawn, now = Date.now() }) {
  try {
    if (!uiDir) return 'absent';
    if (await answers(port)) return 'running';
    mkdirSync(dir, { recursive: true });
    if (!takeLock(dir, STARTING, now)) return 'busy';
    const child = start(process.execPath, [join(uiDir, ...VITE_BIN), '--host', HOST, '--port', String(port), '--strictPort'], { cwd: uiDir, detached: true, stdio: 'ignore', windowsHide: true, env: process.env });
    child.on('error', () => rmSync(join(dir, STARTING), { force: true }));
    child.unref();
    writeFileSync(join(dir, LEASE), JSON.stringify({ pid: child.pid, port, startedAt: new Date(now).toISOString() }));
    return 'started';
  } catch {
    return 'failed';
  }
}

export function stopVite(dir) {
  try {
    const lease = JSON.parse(readFileSync(join(dir, LEASE), 'utf8'));
    rmSync(join(dir, LEASE), { force: true });
    if (Number.isInteger(lease.pid) && pidAlive(lease.pid)) process.kill(lease.pid);
  } catch {
    /* no lease, or the process is already gone */
  }
}
