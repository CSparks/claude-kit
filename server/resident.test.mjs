// resident.test.mjs — the web UI comes up from a hook, stays one server, comes back after a kill and ends when no Claude process
// has run for a while (KIT-D185, KIT-T291). Drives the REAL entry point and the real ensure hook on an ephemeral port, with a
// throwaway Claude home; timings are shortened by environment. Run: node --test server/resident.test.mjs

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { hookFile } from '../hooks/legacy/lib/hook-file.mjs';
import { liveLease, pidAlive, readLease } from '../hooks/lib/web-ui.mjs';
import { keepAlive, newerRuntime } from './resident.mjs';
import { claudeRunning } from './lib/claude-running.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const ENSURE = hookFile('web-ui-ensure.mjs');
const SERVER = join(ROOT, 'server', 'index.mjs');
const LINK_TYPE = process.platform === 'win32' ? 'junction' : 'dir';
const POLL_MS = 100;
const WAIT_MS = 20 * 1000;
const LIMITS = { idleMs: 1000, goneMs: 500 };

const base = mkdtempSync(join(tmpdir(), 'kit-web-'));
const home = join(base, 'home');
const dir = join(home, 'claude-kit-web');
mkdirSync(home);
const freePort = () => new Promise((resolve) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); }); });
const port = await freePort();
const env = {
  ...process.env, CLAUDE_HOME: home, CLAUDE_PLUGIN_ROOT: join(base, 'plugin'), CLAUDE_KIT_REGISTRY: join(base, 'registry.json'), KIT_SERVER_PORT: String(port),
  KIT_WEB_CLAUDE_CHECK: 'none', KIT_WEB_CHECK_MS: '250', KIT_WEB_IDLE_MS: '2500', KIT_WEB_GONE_MS: '800',
  CLAUDE_KIT_DB: '',
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const ensure = () => new Promise((resolve) => { const child = spawn(process.execPath, [ENSURE], { env, stdio: 'ignore', windowsHide: true }); child.on('close', resolve); });
const identity = async () => { try { return (await (await fetch(`http://127.0.0.1:${port}/api/resident`)).json()).data; } catch { return null; } };

async function until(check) {
  const limit = Date.now() + WAIT_MS;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > limit) return null;
    await sleep(POLL_MS);
  }
}

after(() => {
  const lease = readLease(dir);
  if (lease && pidAlive(lease.pid)) { try { process.kill(lease.pid); } catch { /* gone */ } }
  rmSync(base, { recursive: true, force: true });
});

test('keepAlive: recent activity or a Claude process keeps it; none for the grace period ends it', () => {
  const noClaude = { activeAgeMs: 5000, claude: () => false };
  assert.equal(keepAlive(1000, { noneSince: 0 }, { activeAgeMs: 10, claude: () => assert.fail('not asked while active') }, LIMITS).stay, true);
  assert.equal(keepAlive(1000, { noneSince: 0 }, { activeAgeMs: 5000, claude: () => true }, LIMITS).stay, true);
  const first = keepAlive(1000, { noneSince: 0 }, noClaude, LIMITS);
  assert.deepEqual(first, { stay: true, noneSince: 1000 });
  assert.equal(keepAlive(1400, first, noClaude, LIMITS).stay, true);
  assert.equal(keepAlive(1600, first, noClaude, LIMITS).stay, false);
  assert.equal(keepAlive(1700, { noneSince: 1000 }, { activeAgeMs: 5000, claude: () => true }, LIMITS).noneSince, 0, 'a process seen again restarts the grace period');
});

test('claudeRunning: a failed check answers yes, so the UI is never taken down on a guess', () => {
  assert.equal(claudeRunning({ env: {}, run: () => ({ status: 1, stdout: '' }) }), true);
  assert.equal(claudeRunning({ env: {}, run: () => { throw new Error('no shell'); } }), true);
  assert.equal(claudeRunning({ env: { KIT_WEB_CLAUDE_CHECK: 'none' } }), false);
});

test('newerRuntime: names the folder `current` moved to, and nothing for a checkout or the current one', () => {
  const rt = realpathSync(mkdtempSync(join(tmpdir(), 'kit-web-rt-')));
  try {
    for (const sha of ['aaa1111', 'bbb2222']) mkdirSync(join(rt, sha));
    symlinkSync(join(rt, 'aaa1111'), join(rt, 'current'), LINK_TYPE);
    assert.equal(newerRuntime(join(rt, 'aaa1111')), '');
    assert.equal(newerRuntime(join(rt, 'bbb2222')), join(rt, 'aaa1111'));
    assert.equal(newerRuntime(ROOT), '');
  } finally { rmSync(rt, { recursive: true, force: true }); }
});

test('two hooks at the same moment start one server; a direct second start ends at once; the page is served', async () => {
  await Promise.all([ensure(), ensure()]);
  const who = await until(identity);
  assert.ok(who, 'the server answers its identity route');
  assert.equal(who.service, 'claude-kit-web');
  const lease = liveLease(dir);
  assert.equal(lease.pid, who.pid);
  assert.equal(lease.port, port);
  assert.equal(lease.dbPath, join(dirname(env.CLAUDE_KIT_REGISTRY), 'claude-kit-cache', 'workflow.db'), 'the lease names the cache file the server reads, the machine\'s one beside the registry');
  const second = spawnSync(process.execPath, [SERVER], { env, encoding: 'utf8', windowsHide: true, timeout: WAIT_MS });
  assert.equal(second.status, 0);
  assert.equal((await identity()).pid, who.pid, 'the first server still answers');
  const page = await fetch(`http://127.0.0.1:${port}/`);
  assert.equal(page.status, 200);
  assert.match(await page.text(), /<div id="root">/);
});

test('a killed server comes back at the next hook', async () => {
  const before = await identity();
  process.kill(before.pid);
  assert.ok(await until(() => !pidAlive(before.pid)), 'the old server is gone');
  await ensure();
  const after = await until(async () => { const who = await identity(); return who && who.pid !== before.pid ? who : null; });
  assert.ok(after, 'a new server answers');
  assert.equal(liveLease(dir).pid, after.pid);
});

test('with no hook and no Claude process the server ends itself and removes its lease', async () => {
  const who = await identity();
  assert.ok(await until(() => !pidAlive(who.pid)), 'the server ended');
  assert.equal(readLease(dir), null);
  writeFileSync(join(base, 'done'), '');
});

test('a copy that brings the built page leaves the port to the hook service', async () => {
  const copy = join(base, 'abc1234');
  for (const part of ['server', 'hooks', 'scripts']) cpSync(join(ROOT, part), join(copy, part), { recursive: true });
  mkdirSync(join(copy, 'web-page'));
  writeFileSync(join(copy, 'web-page', 'index.html'), '');
  const away = join(base, 'away');
  const own = { ...env, CLAUDE_HOME: away, KIT_SERVER_PORT: String(await freePort()) };
  const started = spawnSync(process.execPath, [join(copy, 'server', 'index.mjs')], { env: own, encoding: 'utf8', windowsHide: true, timeout: WAIT_MS });
  assert.equal(started.status, 0, started.stderr);
  assert.equal(readLease(join(away, 'claude-kit-web')), null);
});
