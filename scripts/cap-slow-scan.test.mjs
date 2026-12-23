#!/usr/bin/env node
// cap-slow-scan.test.mjs — cap and `t new` write the item and print its id before the slow work over the store
// (KIT-T2171): a capture killed during its scan, or whose scan or index rebuild fails, leaves a whole item, printed.
// Run: node scripts/cap-slow-scan.test.mjs

import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cleanup, reporter } from '../hooks/test-harness.mjs';

const { ok, done } = reporter('cap-slow-scan');
const CAP = fileURLToPath(new URL('./cap.mjs', import.meta.url));
const T = fileURLToPath(new URL('./t.mjs', import.meta.url));
const CONFIG = 'classifications:\n  bug:     { routes_to: tickets, priority: high, blocking: never }\nids:\n  key: "SLW"\n  prefix: "SLW-T"\n  pad: 3\n';
const TICKET = '---\nid: SLW-T001\ntitle: an older ticket\ntype: bug\nstatus: todo\npriority: high\n---\n## Description\nolder\n';
const STUCK_MS = 60000;
const SEEN_MS = 30000;
const TEXT = 'the capture that must survive its scan';

// The store's lapsed-ticket scan never returns: a preload holds every file it reads.
const stuckScan = (dir) => {
  const file = join(dir, 'stuck-scan.mjs');
  writeFileSync(file, `import fs from 'node:fs';
import { syncBuiltinESMExports } from 'node:module';
const read = fs.readFileSync;
fs.readFileSync = function (...args) {
  if (String(new Error().stack).includes('lapsed-reopen.mjs'))Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ${STUCK_MS});
  return read.apply(this, args);
};
syncBuiltinESMExports();
`);
  return pathToFileURL(file).href;
};

const makeRepo = () => {
  const root = mkdtempSync(join(tmpdir(), 'kit-cap-slow-'));
  mkdirSync(join(root, '.ai', 'inbox'), { recursive: true });
  mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
  writeFileSync(join(root, '.ai', 'config.yml'), CONFIG);
  writeFileSync(join(root, '.ai', 'tickets', 'SLW-T001-older.md'), TICKET);
  return root;
};
const env = (extra = {}) => ({ ...process.env, CLAUDE_KIT_REGISTRY: join(tmpdir(), 'no-registry-for-cap-slow-scan.json'), CLAUDE_KIT_BUG_STORE: 'off', ...extra });

// Starts cap with the scan stuck, waits for its first whole output line, then kills it.
const killedMidScan = (root, extra) => new Promise((resolve) => {
  const child = spawn(process.execPath, ['--import', stuckScan(root), CAP, 'bug', TEXT], { cwd: root, env: env(extra), stdio: ['ignore', 'pipe', 'ignore'] });
  let out = '';
  const limit = setTimeout(() => child.kill(), SEEN_MS);
  child.stdout.on('data', (d) => { out += d; if (out.includes('\n')) child.kill(); });
  child.on('exit', (status, signal) => { clearTimeout(limit); resolve({ out, killed: signal !== null || status !== 0 }); });
});

try {
  const repo = makeRepo();
  const inbox = await killedMidScan(repo);
  const [note] = readdirSync(join(repo, '.ai', 'inbox'));
  ok('a capture killed during its scan has printed the item', inbox.killed && inbox.out.startsWith(`captured (bug) ->`) && inbox.out.includes(note));
  ok('and the item is whole', readFileSync(join(repo, '.ai', 'inbox', note), 'utf8').startsWith(`(bug) ${TEXT}\n`));

  const store = makeRepo();
  const kit = await killedMidScan(store, { CLAUDE_KIT_BUG_STORE: store });
  const ticket = readdirSync(join(store, '.ai', 'tickets')).find((n) => n.startsWith('SLW-T002'));
  const body = ticket ? readFileSync(join(store, '.ai', 'tickets', ticket), 'utf8') : '';
  ok('a kit ticket killed during its scan has printed its id', kit.killed && kit.out.startsWith('filed SLW-T002 (kit-bug)'));
  ok('and the ticket is whole', body.includes(TEXT) && /^labels: \[kit-bug\]$/m.test(body) && body.includes('## History'));

  const broken = makeRepo();
  mkdirSync(join(broken, '.ai', 'tickets', 'SLW-T009-unreadable.md'));
  const failed = spawnSync(process.execPath, [CAP, 'bug', TEXT], { cwd: broken, env: env(), encoding: 'utf8' });
  ok('a failing scan leaves the item written and printed last', failed.status === 0 && /^captured \(bug\)/.test(failed.stdout.trim().split('\n').at(-1)) && readdirSync(join(broken, '.ai', 'inbox')).length === 1);
  ok('and says the scan failed', /scan.*failed|failed.*scan|reopen-on-collision failed/.test(failed.stderr));

  const made = makeRepo();
  const indexer = join(made, 'broken-indexer.mjs');
  writeFileSync(indexer, 'process.exit(1);\n');
  const created = spawnSync(process.execPath, [T, 'new', 'bug', 'a ticket whose index rebuild fails'], { cwd: made, env: env({ CLAUDE_KIT_INDEXER: indexer }), encoding: 'utf8' });
  ok('t new prints the id when the index rebuild fails, and reports the failure', created.status === 0 && /^new: SLW-T002 /.test(created.stdout) && /board index failed/.test(created.stderr));
  ok('and its ticket is whole', readdirSync(join(made, '.ai', 'tickets')).some((n) => n.startsWith('SLW-T002') && readFileSync(join(made, '.ai', 'tickets', n), 'utf8').includes('## History')));
} finally { cleanup(); }
done();
