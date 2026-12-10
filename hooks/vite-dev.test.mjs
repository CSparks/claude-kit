// vite-dev.test.mjs — the Vite page server (port 5173) starts beside the resident server from the same hook, counts an answering
// port as started, ends with the resident, and is the address the hooks print (KIT-T1896). The hook runs for real against a
// throwaway Claude home, a registry naming a fake kit checkout whose Vite is a stub that listens on the port it is given, and
// ephemeral ports. Run: node --test hooks/vite-dev.test.mjs

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ensureVite, kitUiDir, pageUrl, portAnswers, stopVite } from './lib/vite-dev.mjs';
import { liveLease, pidAlive, readLease } from './lib/web-ui.mjs';

const ENSURE = join(dirname(fileURLToPath(import.meta.url)), 'web-ui-ensure.mjs');
const POLL_MS = 100;
const WAIT_MS = 20 * 1000;
delete process.env.CLAUDE_KIT_REPO;
const base = mkdtempSync(join(tmpdir(), 'kit-vite-'));
const home = join(base, 'home');
const web = join(home, 'claude-kit-web');
const repo = join(base, 'kit');
const ui = join(repo, 'ui');
const stub = join(ui, 'node_modules', 'vite', 'bin', 'vite.js');
const registry = join(base, 'registry.json');
mkdirSync(join(stub, '..'), { recursive: true });
mkdirSync(home, { recursive: true });
writeFileSync(join(repo, 'package.json'), JSON.stringify({ name: 'claude-kit' }));
writeFileSync(join(ui, 'vite.config.ts'), '');
writeFileSync(stub, `const args = process.argv; const port = Number(args[args.indexOf('--port') + 1]);
require('node:net').createServer((s) => s.end()).listen(port, args[args.indexOf('--host') + 1]);\n`);
writeFileSync(registry, JSON.stringify({ projects: { 'claude-kit': repo } }));

const freePort = () => new Promise((resolve) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); }); });
const vitePort = await freePort();
const apiPort = await freePort();
const env = {
  ...process.env, CLAUDE_HOME: home, CLAUDE_PLUGIN_ROOT: join(base, 'plugin'), CLAUDE_KIT_REGISTRY: registry, KIT_VITE_PORT: String(vitePort),
  KIT_SERVER_PORT: String(apiPort), KIT_WEB_CLAUDE_CHECK: 'none', KIT_WEB_CHECK_MS: '250', KIT_WEB_IDLE_MS: '2500', KIT_WEB_GONE_MS: '800',
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const ensure = () => new Promise((resolve) => { const child = spawn(process.execPath, [ENSURE], { env, stdio: 'ignore', windowsHide: true }); child.on('close', resolve); });
const viteLease = () => { try { return JSON.parse(readFileSync(join(web, 'vite.json'), 'utf8')); } catch { return null; } };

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
  for (const pid of [viteLease()?.pid, readLease(web)?.pid]) { if (pid && pidAlive(pid)) { try { process.kill(pid); } catch { /* gone */ } } }
  rmSync(base, { recursive: true, force: true });
});

const withRegistry = (file, run) => {
  const before = process.env.CLAUDE_KIT_REGISTRY;
  process.env.CLAUDE_KIT_REGISTRY = file;
  try { return run(); } finally { if (before === undefined) delete process.env.CLAUDE_KIT_REGISTRY; else process.env.CLAUDE_KIT_REGISTRY = before; }
};

test('kitUiDir finds the live checkout through the registry, and nothing for a registry without one', () => {
  assert.equal(withRegistry(registry, kitUiDir), ui);
  assert.equal(withRegistry(join(base, 'missing.json'), kitUiDir), '');
});

function fakeKit(name, { packageName = 'claude-kit', viteLink = '' } = {}) {
  const root = join(base, name);
  const vite = join(root, 'ui', 'node_modules', 'vite');
  mkdirSync(join(root, 'ui'), { recursive: true });
  writeFileSync(join(root, 'package.json'), JSON.stringify({ name: packageName }));
  writeFileSync(join(root, 'ui', 'vite.config.ts'), '');
  if (viteLink) {
    mkdirSync(join(viteLink, 'bin'), { recursive: true });
    writeFileSync(join(viteLink, 'bin', 'vite.js'), '');
    mkdirSync(join(vite, '..'), { recursive: true });
    symlinkSync(viteLink, vite, 'junction');
  } else {
    mkdirSync(join(vite, 'bin'), { recursive: true });
    writeFileSync(join(vite, 'bin', 'vite.js'), '');
  }
  return root;
}
const registryOf = (name, projects) => { const file = join(base, `${name}.json`); writeFileSync(file, JSON.stringify({ projects })); return file; };
const withEnvRepo = (repoPath, run) => {
  process.env.CLAUDE_KIT_REPO = repoPath;
  try { return run(); } finally { delete process.env.CLAUDE_KIT_REPO; }
};

test('only the named kit checkout is used: a project that claims the kit package name under another entry is never spawned from', async () => {
  const impostor = fakeKit('impostor');
  const claims = registryOf('claims', { 'some-app': impostor, 'claude-kit-fork': impostor });
  assert.equal(withRegistry(claims, kitUiDir), '');
  const calls = [];
  const result = await withRegistry(claims, () => ensureVite({ dir: join(base, 'impostor-web'), answers: async () => false, start: (...c) => { calls.push(c); return { pid: 1, on() {}, unref() {} }; } }));
  assert.equal(result, 'absent');
  assert.equal(calls.length, 0, 'nothing was spawned');
});

test('the claude-kit entry must itself be the kit, and an explicit CLAUDE_KIT_REPO takes its place', () => {
  const notKit = fakeKit('not-kit', { packageName: 'other-app' });
  const real = fakeKit('real');
  assert.equal(withRegistry(registryOf('wrong-entry', { 'claude-kit': notKit }), kitUiDir), '');
  const decoy = registryOf('decoy', { 'claude-kit': notKit });
  assert.equal(withRegistry(decoy, () => withEnvRepo(real, kitUiDir)), join(real, 'ui'));
  assert.equal(withRegistry(decoy, () => withEnvRepo(notKit, kitUiDir)), '');
});

test('a Vite or ui folder that leads outside the kit checkout is never spawned', () => {
  const outside = join(base, 'outside-vite');
  const escaping = fakeKit('escaping', { viteLink: outside });
  assert.equal(withRegistry(registryOf('escape', { 'claude-kit': escaping }), kitUiDir), '');
});

test('pageUrl is the Vite page when a checkout is found, else the resident server address', () => {
  withRegistry(registry, () => assert.equal(pageUrl(web, '/questions'), 'http://127.0.0.1:5173/questions'));
  withRegistry(join(base, 'missing.json'), () => assert.equal(pageUrl(web, '/questions'), 'http://127.0.0.1:4319/questions'));
});

test('ensureVite: no checkout is absent, an answering port is running with nothing spawned, else it spawns Vite strict on the port', async () => {
  const fakeChild = { pid: 4242, on() {}, unref() {} };
  const calls = [];
  const start = (...call) => { calls.push(call); return fakeChild; };
  const dir = join(base, 'unit');
  assert.equal(await ensureVite({ dir, uiDir: '', answers: async () => false, start }), 'absent');
  assert.equal(await ensureVite({ dir, uiDir: ui, port: 5999, answers: async () => true, start }), 'running');
  assert.equal(calls.length, 0, 'an answering port starts nothing');
  assert.equal(await ensureVite({ dir, uiDir: ui, port: 5999, answers: async () => false, start }), 'started');
  const [exe, args, options] = calls[0];
  assert.equal(exe, process.execPath);
  assert.deepEqual(args, [stub, '--host', '127.0.0.1', '--port', '5999', '--strictPort']);
  assert.equal(options.cwd, ui);
  assert.equal(JSON.parse(readFileSync(join(dir, 'vite.json'), 'utf8')).pid, 4242);
  assert.equal(await ensureVite({ dir, uiDir: ui, port: 5999, answers: async () => false, start }), 'busy', 'a second start inside the lock window spawns nothing');
  assert.equal(calls.length, 1);
});

test('the hook starts Vite beside the resident server, a second hook starts nothing, and an answering port is left alone', async () => {
  await Promise.all([ensure(), ensure()]);
  assert.ok(await until(() => portAnswers(vitePort)), 'the page server answers');
  assert.ok(await until(() => liveLease(web)), 'the resident server holds its lease');
  const first = viteLease();
  assert.ok(first && pidAlive(first.pid), 'a lease names the Vite the kit started');
  await ensure();
  assert.equal(viteLease().pid, first.pid, 'a later hook leaves it be');
});

test('with no hook and no Claude process the resident server ends and takes the Vite it started with it', async () => {
  const vite = viteLease();
  assert.ok(await until(() => !pidAlive(vite.pid)), 'the Vite process ended');
  assert.equal(await portAnswers(vitePort), false);
  assert.equal(readLease(web), null, 'the resident lease is gone too');
});

test('a Vite started by hand is counted as started, gets no lease, and stopVite leaves it up', async () => {
  const outsider = await freePort();
  const holder = net.createServer((s) => s.end());
  await new Promise((resolve) => holder.listen(outsider, '127.0.0.1', resolve));
  const dir = join(base, 'by-hand');
  try {
    assert.equal(await ensureVite({ dir, uiDir: ui, port: outsider }), 'running');
    assert.equal(existsSync(join(dir, 'vite.json')), false);
    stopVite(dir);
    assert.equal(await portAnswers(outsider), true);
  } finally { holder.close(); }
});
