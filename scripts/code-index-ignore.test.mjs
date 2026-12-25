#!/usr/bin/env node
// A tree that becomes ignored leaves the code index on the next refresh (KIT-T2072 follow-up): an untracked scratch folder q
// indexed while it was unignored is dropped once a .gitignore names it, instead of staying searchable forever.
// Run: node scripts/code-index-ignore.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import assert from 'node:assert/strict';

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const cache = mkdtempSync(join(tmpdir(), 'cii-cache-'));
const repo = mkdtempSync(join(tmpdir(), 'cii-repo-'));
process.env.CLAUDE_KIT_CODE_INDEX_DIR = cache;
const { refreshIndex } = await import('./code-index.mjs');
const put = (rel, text) => { mkdirSync(dirname(join(repo, rel)), { recursive: true }); writeFileSync(join(repo, rel), text); };
const paths = async () => { const idx = await refreshIndex(repo, { tickets: false }); const rel = idx.files.map((f) => f.rel); idx.handle?.close(); return rel; };

put('src/lib.rs', 'pub fn camp() {}\n');
put('scratch/probe/notes.txt', 'scratch copy of camp\n');
put('target/probe/notes.txt', 'build output naming camp\n');
put('src/target/aim.rs', 'pub fn aim() {}\n');
execFileSync('git', ['init', '-q'], { cwd: repo });
execFileSync('git', ['add', 'src/lib.rs'], { cwd: repo });
execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', 'commit', '-qm', 'one'], { cwd: repo });

try {
  await test('an untracked, unignored scratch file is indexed (control)', async () => {
    assert.ok((await paths()).includes('scratch/probe/notes.txt'));
  });
  await test('untracked build output is left out unignored, a source folder under src/ sharing the name is not', async () => {
    const now = await paths();
    assert.ok(!now.includes('target/probe/notes.txt'), `indexed: ${now.join(', ')}`);
    assert.ok(now.includes('src/target/aim.rs'));
    put('target/later.txt', 'written after the first refresh\n');
    assert.ok(!(await paths()).includes('target/later.txt'), 'the warm refresh took it');
  });
  await test('a search naming the left-out folder still reads it from disk', async () => {
    const { codeVerbRows } = await import('./code-index-query.mjs');
    const rows = await codeVerbRows('code', ['build output naming', '--path', 'target'], repo);
    assert.ok(rows.some((r) => r.loc.startsWith('target/probe/notes.txt')), JSON.stringify(rows));
  });
  await test('once .gitignore names the folder, the next refresh drops its files', async () => {
    put('.gitignore', '/scratch/\n');
    const now = await paths();
    assert.ok(!now.includes('scratch/probe/notes.txt'), `still indexed: ${now.join(', ')}`);
    assert.ok(now.includes('src/lib.rs'));
  });
} finally {
  rmSync(repo, { recursive: true, force: true });
  rmSync(cache, { recursive: true, force: true });
}

console.log(`\ncode-index-ignore: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
