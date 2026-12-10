// vite-dev — the page server of the kit web UI: the Vite dev server on 127.0.0.1:5173, run from the live kit checkout so an edit to
// ui/src shows at once (KIT-T1896). The resident server (lib/web-ui.mjs, port 4319) stays the data API behind it; Vite proxies /api.
// One page server per machine: a port that already answers counts as started, whoever started it, and a second start ends quietly
// (`--strictPort`). Only a Vite this module spawned gets a lease, and only that one is ended with the resident.
//
//   VITE_PORT                          -> the page server's port (KIT_VITE_PORT overrides it for a test)
//   kitUiDir()                         -> the live checkout's ui folder when the registry names one with Vite installed, else ''
//   pageUrl(dir, path?)                -> the address to open: the Vite page, else the resident server's own address
//   ensureVite({ dir, uiDir?, port?, answers?, start?, now? }) -> 'running' | 'started' | 'busy' | 'failed' | 'absent'
//   stopVite(dir)                      -> ends the Vite this module started, when it is still alive
//   portAnswers(port, timeoutMs?)      -> true when something accepts a connection on 127.0.0.1:port

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import net from 'node:net';
import { join } from 'node:path';
import { isKitCheckout } from './kit-checkout.mjs';
import { readRegistry } from './registry.mjs';
import { HOST, pidAlive, takeLock, webUrl } from './web-ui.mjs';

const DEFAULT_VITE_PORT = 5173;
const LEASE = 'vite.json';
const STARTING = 'vite-starting.lock';
const PROBE_MS = 400;
const VITE_BIN = ['node_modules', 'vite', 'bin', 'vite.js'];

export const vitePort = () => Number(process.env.KIT_VITE_PORT) || DEFAULT_VITE_PORT;

/** The ui folder of the live kit checkout, found through the machine registry; '' when there is none or Vite is not installed. */
export function kitUiDir() {
  for (const repo of Object.values(readRegistry().projects)) {
    const ui = join(String(repo), 'ui');
    if (isKitCheckout(repo) && existsSync(join(ui, 'vite.config.ts')) && existsSync(join(ui, ...VITE_BIN))) return ui;
  }
  return '';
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
