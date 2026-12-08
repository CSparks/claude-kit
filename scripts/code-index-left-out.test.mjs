#!/usr/bin/env node
// The code index covers every C++ spelling (.cc .cxx .hh .hxx …), assembly and build scripts, re-lists a repo whose cache
// predates a file-type change, and an empty answer names the text file types and oversize files the index leaves out (KIT-T1833).
// Run: node scripts/code-index-left-out.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import assert from 'node:assert/strict';
import { indexDbPath, openIndex, refreshIndex } from './code-index.mjs';
import { codeVerbRows } from './code-index-query.mjs';
import { classify } from './code-index-extract.mjs';
import { leftOut } from './code-index-source.mjs';

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const cache = mkdtempSync(join(tmpdir(), 'ci-out-cache-'));
process.env.CLAUDE_KIT_CODE_INDEX_DIR = cache;
const root = mkdtempSync(join(tmpdir(), 'ci-out-repo-'));
const put = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
put('package.json', '{}');
put('dsp/chords/chord_bank.cc', 'void ChordBank::Init() {}\n');
put('dsp/chords/chord_bank.h', 'class ChordBank { void Init(); };\n');
put('dsp/startup.s', 'Reset_Handler: b main\n');
put('data/map-a.xml', '<map/>\n');
put('data/map-b.xml', '<map/>\n');
put('data/icon.png', Buffer.from([137, 80, 78, 71, 0, 0, 0, 1]));
put('data/table.h', `// ${'x'.repeat(1_600_000)}\n`);

const dbPath = join(cache, 'i.db');
const refresh = (r, options) => refreshIndex(r, { ...options, dbPath });
const locs = async (args) => (await codeVerbRows('code', args, root, refresh)).map((r) => r.loc).filter(Boolean);
const text = async (args) => (await codeVerbRows('code', args, root, refresh)).map((r) => r.text || '').join('\n');

try {
  await test('every C++ spelling, assembly and build-script extension is classified as code', () => {
    for (const [file, lang] of [['a.cc', 'cpp'], ['a.cxx', 'cpp'], ['a.hh', 'cpp'], ['a.hxx', 'cpp'], ['a.ipp', 'cpp'], ['a.mm', 'cpp'], ['a.s', 'asm'], ['a.asm', 'asm'], ['a.cmake', 'cmake'], ['a.bat', 'bat']]) {
      assert.deepEqual(classify(`x/${file}`), { kind: 'code', lang }, file);
    }
  });

  await test('q code finds text that stands only in a .cc file, and --lang cpp reaches it', async () => {
    assert.deepEqual(await locs(['ChordBank::Init']), ['dsp/chords/chord_bank.cc:1']);
    assert.ok((await locs(['ChordBank::Init', '--lang', 'cc'])).includes('dsp/chords/chord_bank.cc:1'));
  });

  await test('q file lists the .cc beside the .h', async () => {
    const rows = await codeVerbRows('file', ['dsp/chords/*'], root, refresh);
    const names = rows.map((r) => r.loc || r.path || '').join(' ');
    assert.match(names, /chord_bank\.cc/);
    assert.match(names, /chord_bank\.h/);
  });

  await test('a cache taken before the file-type change is re-listed, so the missing .cc comes back', async () => {
    execFileSync('git', ['init', '-q'], { cwd: root });
    execFileSync('git', ['add', '-A'], { cwd: root });
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'init'], { cwd: root });
    await refresh(root);
    const db = await openIndex(root, dbPath);
    db.run("DELETE FROM content WHERE rowid IN (SELECT id FROM files WHERE path LIKE '%.cc')");
    db.run("DELETE FROM files WHERE path LIKE '%.cc'");
    db.run("DELETE FROM meta WHERE key = 'classify'");
    db.close();
    assert.deepEqual(await locs(['ChordBank::Init']), ['dsp/chords/chord_bank.cc:1']);
  });

  await test('leftOut names each text type the index skips with its count, and the files over the size cap; binary types are not listed', () => {
    const out = leftOut(root);
    assert.deepEqual(out.types, [['.xml', 2]]);
    assert.deepEqual(out.tooLarge, ['data/table.h']);
  });

  await test('an empty answer says what the index leaves out, by name', async () => {
    const said = await text(['zz_no_such_text_zz']);
    assert.match(said, /NOT searched: text files the index skips: \.xml \(2\)/);
    assert.match(said, /data\/table\.h/);
    assert.match(said, /--path/);
  });

  await test('control: an answer with hits carries no such note', async () => {
    assert.doesNotMatch(await text(['ChordBank::Init']), /the index skips/);
  });
} finally {
  rmSync(root, { recursive: true, force: true });
  try { rmSync(cache, { recursive: true, force: true }); } catch { /* the index database stays open until exit */ }
}

console.log(`\ncode-index-left-out: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
