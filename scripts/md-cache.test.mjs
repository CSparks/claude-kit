#!/usr/bin/env node
// md-cache.test.mjs — the cache refresh after a store write is verified, not assumed (KIT-T1901): the cache file is the one the
// live web server names, the row read back must equal the file, a ticket's served answer must be newer than the write, and the
// md-apply command exits 3 with a loud report when any of it fails. Run: node scripts/md-cache.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const base = mkdtempSync(join(tmpdir(), 'kit-md-cache-'));
const repo = join(base, 'repo');
const registry = join(base, 'registry.json');
process.env.CLAUDE_KIT_REGISTRY = registry;
const { cacheTarget, cachedBody, refreshCache, settlePage } = await import('./md-cache.mjs');
const { extractBody } = await import('./md-apply.mjs');

const here = dirname(fileURLToPath(import.meta.url));
const aiDir = join(repo, '.ai');
const ticketPath = join(aiDir, 'tickets', 'ZZ-T001-x.md');
const front = '---\nid: ZZ-T001\ntitle: x\nstatus: todo\n---\n\n';
const tail = '\n\n## History\n- [2026-12-10 10:00] (created) x\n';
const ticketText = (notes) => `${front}## Description\nwhy it matters\n\n## Notes\n${notes}${tail}`;
const MARKED = 'path crates/`rdg-world`/src and `x`';
const CLEAN = 'path crates/rdg-world/src and x';
const item = { project: 'zz', aiDir, root: repo, id: 'ZZ-T001', path: ticketPath };
const backticksIn = (text) => (text.match(/`/g) || []).length;

mkdirSync(join(aiDir, 'tickets'), { recursive: true });
writeFileSync(join(aiDir, 'config.yml'), 'ids:\n  key: "ZZ"\n  pad: 3\n');
writeFileSync(registry, JSON.stringify({ projects: { zz: repo } }));
writeFileSync(ticketPath, ticketText(MARKED));

let passed = 0;
const ok = async (name, fn) => { await fn(); passed += 1; console.log(`  ok    ${name}`); };
const dbPath = join(base, 'cache.db');
const target = { dbPath, port: 0 };

try {
  await ok('the cache file is the one the live server names; a dead, relative, missing or absent name falls back to the default', async () => {
    const dir = join(base, 'web');
    mkdirSync(dir);
    const lease = (fields) => writeFileSync(join(dir, 'server.json'), JSON.stringify({ port: 4321, ...fields }));
    const named = join(base, 'named.db');
    writeFileSync(named, '');
    lease({ pid: process.pid, dbPath: named });
    assert.deepEqual(cacheTarget(dir), { dbPath: named, port: 4321, fromServer: true });
    const dead = spawnSync(process.execPath, ['-e', '']).pid;
    lease({ pid: dead, dbPath: named });
    assert.equal(cacheTarget(dir).fromServer, false);
    for (const dbName of ['relative/named.db', join(base, 'absent.db'), join(base, 'named.txt'), undefined]) {
      lease({ pid: process.pid, dbPath: dbName });
      assert.deepEqual([cacheTarget(dir).fromServer, cacheTarget(dir).port], [false, 4321], String(dbName));
    }
  });

  await ok('a real hydrate then read-back passes, and the cache holds the file body', async () => {
    const r = await refreshCache(item, { target });
    assert.deepEqual([r.ok, r.dbPath], [true, dbPath]);
    assert.equal(backticksIn((await cachedBody(dbPath, item.id)).body), backticksIn(MARKED));
  });

  await ok('a hydrate that changes nothing is caught: the cache still holds the old body, the report names the counts', async () => {
    writeFileSync(ticketPath, ticketText(CLEAN));
    const r = await refreshCache(item, { target, hydrateFn: async () => ({ ok: true }) });
    assert.equal(r.ok, false);
    assert.match(r.reason, /holds a different body for ZZ-T001 than the file \(4 backticks cached, 0 in the file\)/);
    const fixed = await refreshCache(item, { target });
    assert.equal(fixed.ok, true);
    assert.equal(backticksIn((await cachedBody(dbPath, item.id)).body), 0);
  });

  await ok('a skipped hydrate, an unregistered root, a missing row and a thrown error are each a failure with a reason', async () => {
    const calls = [];
    const skipped = await refreshCache(item, { target, hydrateFn: async () => ({ ok: false, reason: 'unregistered-root' }) });
    assert.match(skipped.reason, /skipped \(unregistered-root\)/);
    const refused = await refreshCache(item, { target, registered: () => false, hydrateFn: async (a) => { calls.push(a); return { ok: true }; } });
    assert.match(refused.reason, /not a registered project/);
    assert.equal(calls.length, 0, 'an unregistered root is never hydrated');
    const gone = await refreshCache({ ...item, id: 'ZZ-T404' }, { target, hydrateFn: async () => ({ ok: true }) });
    assert.match(gone.reason, /ZZ-T404 is not in the cache/);
    const thrown = await refreshCache(item, { target, hydrateFn: async () => { throw new Error('database is locked'); } });
    assert.deepEqual([thrown.ok, thrown.reason], [false, 'the cache refresh failed: database is locked']);
    assert.equal((await refreshCache({ ...item, root: '' }, { target })).ok, false);
  });

  await ok('the served answer must be newer than the write: stale answers are read past, never accepted', async () => {
    const since = Date.now();
    const answers = [new Date(since - 1000).toISOString(), new Date(since - 500).toISOString(), new Date(since + 10).toISOString()];
    const fetchFn = async () => ({ status: 200, json: async () => ({ meta: { cachedAt: answers.shift() } }) });
    assert.deepEqual(await settlePage({ port: 1, item, since, fetchFn, gapMs: 1 }), { ok: true, checked: true });
    assert.equal(answers.length, 0, 'it read three times');
    const stuck = await settlePage({ port: 1, item, since, tries: 3, gapMs: 1, fetchFn: async () => ({ status: 200, json: async () => ({ meta: { cachedAt: new Date(since - 1).toISOString() } }) }) });
    assert.equal(stuck.ok, false);
    assert.match(stuck.reason, /still answers ZZ-T001 with what it saved before the write/);
    assert.equal((await settlePage({ port: 0, item, since })).checked, false, 'no live server, nothing to read');
    assert.equal((await settlePage({ port: 1, item: { ...item, path: join(aiDir, 'decisions', 'ZZ-D001-d.md') }, since })).checked, false, 'only tickets have a page answer');
    const failing = await refreshCache(item, { target, settle: async () => ({ ok: false, reason: 'page is stale' }) });
    assert.deepEqual([failing.ok, failing.reason], [false, 'page is stale']);
  });

  const run = (cacheFile) => {
    const text = join(base, 'body.md');
    writeFileSync(text, extractBody(item).replace('why it matters', 'why it\n\nmatters'));
    const env = { ...process.env, CLAUDE_KIT_REGISTRY: registry, CLAUDE_KIT_DB: cacheFile, CLAUDE_HOME: join(base, 'no-home'), RG_UNATTENDED: '1' };
    return spawnSync(process.execPath, [join(here, 'md-apply.mjs'), 'ZZ-T001', text, '--project', 'zz'], { env, encoding: 'utf8' });
  };

  await ok('the md-apply command exits 0 when the cache shows the write', async () => {
    const r = run(dbPath);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /ZZ-T001 reformatted in zz/);
    assert.match((await cachedBody(dbPath, item.id)).body, /why it\n\nmatters/);
  });

  await ok('the md-apply command exits 3 with a loud report when the cache cannot be refreshed, and the write stays', async () => {
    writeFileSync(ticketPath, ticketText(CLEAN));
    const blocker = join(base, 'blocker');
    writeFileSync(blocker, 'a file where a folder is needed');
    const r = run(join(blocker, 'cache.db'));
    assert.equal(r.status, 3, r.stderr);
    assert.match(r.stderr, /!!! ZZ-T001 WAS WRITTEN BUT THE WEB UI DOES NOT SHOW IT !!!/);
    assert.match(r.stderr, /repair: node scripts\/hydrate-db\.mjs --db /);
    assert.match(readFileSync(ticketPath, 'utf8'), /why it\n\nmatters/);
  });

  console.log(`${passed} passed`);
} finally {
  rmSync(base, { recursive: true, force: true });
}
