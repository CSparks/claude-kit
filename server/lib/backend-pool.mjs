// backend-pool — runs the slow part of the web UI (reading the project stores) in a child process, so the server the browser
// talks to never waits on it. Requests to the child run one at a time; one GET asked by many tabs is one request. Answers are
// kept in memory and in `<dir>/backend-cache.json`, so a restarted server shows the last known answer at once.
//
//   createBackend({ file, env?, dir?, freshMs?, waitMs? }) -> { start, get, write, peek, refresh, warm, stop }
//   get(path)  -> { status, body, cachedAt, stale }: the saved answer at once (refreshed behind it when older than freshMs),
//                 else the first answer within waitMs, else throws Warming
//   write(method, path, body) -> forwards a write, then forgets every saved answer

import { fork } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { join } from 'node:path';
import { TOKEN_HEADER } from './request-guard.mjs';
import { STATUS } from './status.mjs';

const FRESH_MS = 5 * 1000;
const WAIT_MS = 2500;
const READY_MS = 30 * 1000;
const JOB_LIMIT_MS = 120 * 1000;
const RESPAWN_MS = 1000;
const SAVE_DELAY_MS = 500;
const MAX_ENTRIES = 400;
const CACHE_FILE = 'backend-cache.json';

export class Warming extends Error {}

function loadSaved(dir) {
  try {
    return new Map(Object.entries(JSON.parse(readFileSync(join(dir, CACHE_FILE), 'utf8'))));
  } catch {
    return new Map();
  }
}

const after = (ms, fn) => setTimeout(fn, ms).unref?.();

export function createBackend({ file, env = process.env, dir, freshMs = FRESH_MS, waitMs = WAIT_MS, spawnChild = fork }) {
  const token = randomBytes(16).toString('hex');
  const cache = dir ? loadSaved(dir) : new Map();
  const inflight = new Map();
  let child = null;
  let port = 0;
  let stopped = false;
  let whenReady;
  let markReady;
  let tail = Promise.resolve();
  let saveTimer = null;

  const resetReady = () => { whenReady = new Promise((resolve) => { markReady = resolve; }); };
  resetReady();

  const save = () => {
    if (!dir || saveTimer) return;
    saveTimer = setTimeout(() => {
      saveTimer = null;
      try {
        mkdirSync(dir, { recursive: true });
        const temp = join(dir, `${CACHE_FILE}.${process.pid}`);
        writeFileSync(temp, JSON.stringify(Object.fromEntries(cache)));
        renameSync(temp, join(dir, CACHE_FILE));
      } catch { /* the saved copy is a convenience */ }
    }, SAVE_DELAY_MS);
    saveTimer.unref?.();
  };

  function start() {
    if (stopped || child) return;
    child = spawnChild(file, [], { env: { ...env, KIT_BACKEND_TOKEN: token }, windowsHide: true, stdio: ['ignore', 'ignore', 'ignore', 'ipc'] });
    child.on('message', (m) => { if (m && m.ready) { port = m.port; markReady(); } });
    child.on('exit', () => {
      child = null;
      port = 0;
      resetReady();
      if (!stopped) after(RESPAWN_MS, start);
    });
    child.on('error', () => {});
  }

  const exchange = (method, path, body) => new Promise((resolve, reject) => {
    const payload = body === undefined ? null : Buffer.from(JSON.stringify(body));
    const headers = { host: `127.0.0.1:${port}`, [TOKEN_HEADER]: token };
    if (payload) Object.assign(headers, { 'content-type': 'application/json', 'content-length': payload.length, origin: `http://127.0.0.1:${port}` });
    const req = http.request({ host: '127.0.0.1', port, method, path, headers, agent: false, timeout: JOB_LIMIT_MS }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve({ status: res.statusCode, body: Buffer.concat(chunks).toString('utf8'), cachedAt: new Date().toISOString() }));
    });
    req.on('timeout', () => req.destroy(new Error('the backend did not answer in time')));
    req.on('error', reject);
    req.end(payload);
  });

  const enqueue = (method, path, body) => {
    const job = tail.then(async () => {
      const started = new Promise((_, no) => after(READY_MS, () => no(new Error('the backend did not start'))));
      await Promise.race([whenReady, started]);
      return exchange(method, path, body);
    });
    tail = job.catch(() => {});
    return job;
  };

  function refresh(path) {
    if (inflight.has(path)) return inflight.get(path);
    const job = enqueue('GET', path).then((answer) => {
      if (answer.status === STATUS.OK) {
        cache.set(path, answer);
        if (cache.size > MAX_ENTRIES) cache.delete(cache.keys().next().value);
        save();
      }
      return answer;
    }).finally(() => inflight.delete(path));
    job.catch(() => {});
    inflight.set(path, job);
    return job;
  }

  async function get(path) {
    const saved = cache.get(path);
    if (saved) {
      const stale = Date.now() - Date.parse(saved.cachedAt) > freshMs;
      if (stale) refresh(path);
      return { ...saved, stale };
    }
    const pending = refresh(path);
    const timeout = new Promise((_, no) => after(waitMs, () => no(new Warming('still reading the project stores'))));
    const answer = await Promise.race([pending, timeout]);
    return { ...answer, stale: false };
  }

  async function write(method, path, body) {
    const answer = await enqueue(method, path, body ?? {});
    cache.clear();
    save();
    return answer;
  }

  async function warm(paths) {
    for (const path of paths) await refresh(path).catch(() => {});
  }

  function stop() {
    stopped = true;
    child?.kill();
  }

  process.on('exit', stop);
  return { start, get, write, peek: (path) => cache.get(path) ?? null, refresh: (path) => { refresh(path); }, warm, stop };
}
