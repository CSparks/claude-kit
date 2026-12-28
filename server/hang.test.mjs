// hang.test.mjs — the web UI's questions, health and page answer at once while the part that reads the project stores is stuck
// (KIT-T1838). The real entry point runs as its own process; the store routes are made to block for 30 s per request, the way a
// rehydrate of every project's cache does on a busy machine. Run: node --test server/hang.test.mjs

import { test, before, after } from 'node:test';
import '../hooks/lib/under-test.mjs';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { freePort } from './browser-dom.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const base = mkdtempSync(join(tmpdir(), 'kit-hang-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
const { addQuestion } = await import('../hooks/lib/asked-store.mjs');

const STALL_MS = 30 * 1000;
const FAST_MS = 300;
const START_LIMIT_MS = 15 * 1000;
const WARMING_LIMIT_MS = 4000;
const TABS = 20;

let server;
let port;
const stopTree = (child) => (process.platform === 'win32' ? spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }) : child.kill());

before(async () => {
  for (let i = 0; i < 12; i += 1) addQuestion(join(home, 'claude-kit-asked'), { project: 'alpha', session: 's', words: `Question number ${i}?`, message: `Question number ${i}?` });
  port = await freePort();
  server = spawn(process.execPath, [join(ROOT, 'server', 'index.mjs')], {
    env: { ...process.env, CLAUDE_PLUGIN_ROOT: join(base, 'plugin'), KIT_SERVER_PORT: String(port), KIT_WEB_CLAUDE_CHECK: 'none', KIT_SLOW_STALL_MS: String(STALL_MS) },
    windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
  });
  await new Promise((resolve, reject) => {
    const limit = setTimeout(() => reject(new Error('the server did not start')), START_LIMIT_MS);
    server.stdout.on('data', (c) => { if (String(c).includes('listening')) { clearTimeout(limit); resolve(); } });
  });
});
after(async () => {
  stopTree(server);
  await new Promise((resolve) => setTimeout(resolve, 500));
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

async function timed(path, init = {}) {
  const started = Date.now();
  const res = await fetch(`http://127.0.0.1:${port}${path}`, { signal: AbortSignal.timeout(START_LIMIT_MS), ...init });
  const text = await res.text();
  return { status: res.status, ms: Date.now() - started, text };
}

test('with every store read stuck for 30 s, the questions, health, identity and the page answer within 300 ms', async () => {
  for (const path of ['/api/questions', '/api/questions/counts', '/api/resident', '/health', '/api/me', '/', '/questions']) {
    const r = await timed(path);
    assert.equal(r.status, 200, path);
    assert.ok(r.ms < FAST_MS, `${path} took ${r.ms} ms`);
  }
  assert.match((await timed('/api/questions')).text, /Question number/);
});

test('a store read that cannot finish says so within seconds and is retryable, and twenty tabs asking at once change nothing for the questions', async () => {
  const tabs = Array.from({ length: TABS }, () => timed('/api/projects'));
  const meanwhile = [];
  for (let i = 0; i < 5; i += 1) meanwhile.push(await timed('/api/questions'));
  assert.ok(meanwhile.every((r) => r.status === 200 && r.ms < FAST_MS), `questions while the tabs wait: ${meanwhile.map((r) => r.ms).join(', ')} ms`);
  for (const r of await Promise.all(tabs)) {
    assert.equal(r.status, 503);
    assert.equal(JSON.parse(r.text).error.code, 'warming');
    assert.ok(r.ms < WARMING_LIMIT_MS, `the wait took ${r.ms} ms`);
  }
});
