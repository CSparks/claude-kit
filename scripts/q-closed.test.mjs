#!/usr/bin/env node
// Clean-room searches (KIT-T2440): `--clean-room` keeps every file under a project's `closed_paths` out of q code, sym,
// file and lines. Each case asserts the closed file's sentinel is absent from the whole answer.
// Run: node scripts/q-closed.test.mjs

import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import assert from 'node:assert/strict';
import { codeVerbRows } from './code-index-query.mjs';
import { linesRows } from './q-lines.mjs';
import { entryTest } from './q-closed.mjs';
import { closedPaths } from '../hooks/lib/config.mjs';

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

process.env.CLAUDE_KIT_CODE_INDEX_DIR = mkdtempSync(join(tmpdir(), 'qc-cache-'));
const repo = (config, files) => {
  const root = mkdtempSync(join(tmpdir(), 'qc-repo-'));
  for (const [rel, text] of Object.entries({ '.ai/config.yml': config, ...files })) {
    mkdirSync(dirname(join(root, rel)), { recursive: true });
    writeFileSync(join(root, rel), text);
  }
  const git = (...args) => spawnSync('git', ['-C', root, ...args], { windowsHide: true });
  git('init', '-q');
  git('add', '.');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'fixture');
  return root;
};

const FILES = {
  'src/open.cpp': 'int sharedname() { return 1; } // openmark\n',
  'vendor/closed/voice.cpp': '// beforemark SECRET\nint sharedname() { return 2; } // SECRET\nint SECRET_fn() { return 3; }\n',
  'vendor/closed/table.dat': 'sharedname SECRET\n',
  'src/dsp/one.h': 'int sharedname_h; // SECRET\n',
};
const root = repo('ids:\n  key: "GAM"\nclosed_paths:\n  - vendor/closed   # third party\n  - "src/**/*.h"\n', FILES);
const bare = repo('ids:\n  key: "BAR"\n', FILES);

const answer = async (cmd, args, at = root) => (await codeVerbRows(cmd, args, at)).map((r) => Object.values(r).join(' ')).join('\n');
const shut = (out) => { assert.ok(!out.includes('SECRET'), out); assert.ok(!out.includes('voice.cpp'), out); };
const refused = (out) => { shut(out); assert.match(out, /clean room: refused/); assert.ok(!/NOT searched|No hits/.test(out), out); };

await test('closed_paths reads a block list and an inline list', () => {
  assert.deepEqual(closedPaths(root), ['vendor/closed', 'src/**/*.h']);
  assert.deepEqual(closedPaths(repo('closed_paths: [a/b, "c"] # why\n', {})), ['a/b', 'c']);
  assert.deepEqual(closedPaths(bare), []);
});

await test('a wide q code leaves closed files out and says so, context lines too', async () => {
  for (const extra of [[], ['-C', '3'], ['-l'], ['--multiline']]) {
    const out = await answer('code', ['sharedname', '--clean-room', ...extra]);
    shut(out);
    assert.ok(out.includes('src/open.cpp'), out);
    assert.match(out, /clean room: closed paths left out/);
  }
});

await test('a search that only closed files match is not read as proof of absence', async () => {
  const out = await answer('code', ['beforemark', '--clean-room']);
  shut(out);
  assert.match(out, /closed paths left out/);
});

await test('q sym and q file leave closed files out', async () => {
  shut(await answer('sym', ['SECRET_fn', '--clean-room']));
  shut(await answer('file', ['voice', '--clean-room']));
});

await test('a closed --path is refused: directory, file, a type the index skips, backslashes and dot-dot', async () => {
  for (const p of ['vendor/closed', 'vendor/closed/voice.cpp', 'vendor/closed/table.dat', 'src\\..\\vendor\\closed', 'src/dsp/one.h', join(root, 'vendor', 'closed')]) {
    refused(await answer('code', ['sharedname', '--clean-room', '--path', p]));
  }
  refused(await answer('code', ['sharedname', '--clean-room', '--path', 'src/open.cpp', '--path', 'vendor/closed']));
});

await test('a closed --dir is refused and a wider --dir leaves it out', async () => {
  refused(await answer('code', ['sharedname', '--clean-room', '--dir', join(root, 'vendor', 'closed')]));
  shut(await answer('code', ['sharedname', '--clean-room', '--dir', join(root, 'vendor')]));
});

await test('--rev keeps closed files out, wide and named', async () => {
  const wide = await answer('code', ['sharedname', '--clean-room', '--rev', 'HEAD', '-C', '3']);
  shut(wide);
  assert.ok(wide.includes('src/open.cpp@HEAD'), wide);
  refused(await answer('code', ['sharedname', '--clean-room', '--rev', 'HEAD', '--path', 'vendor/closed']));
});

await test('q lines refuses a closed file, on disk and at a revision, and prints an open one', () => {
  const lines = (args) => linesRows(args, root).map((r) => Object.values(r).join(' ')).join('\n');
  refused(lines(['vendor/closed/voice.cpp', '--clean-room']));
  refused(lines(['vendor/closed/voice.cpp', '--rev', 'HEAD', '--clean-room']));
  assert.ok(lines(['src/open.cpp', '--clean-room']).includes('openmark'));
});

await test('no declared list: the switch refuses rather than searching everything', async () => {
  refused(await answer('code', ['sharedname', '--clean-room'], bare));
  refused(linesRows(['vendor/closed/voice.cpp', '--clean-room'], bare).map((r) => r.text).join('\n'));
});

await test('a glob entry closes a path with a leading slash (POSIX)', () => {
  assert.ok(entryTest('/r/src/**/*.h')('/r/src/dsp/one.h'));
  assert.ok(entryTest('/r/src/*')('/r/src/dsp/one.h'));
  assert.ok(!entryTest('/r/src/**/*.h')('/r/src/open.cpp'));
});

await test('the q command line itself takes the switch for code and lines', () => {
  const q = join(import.meta.dirname, 'q.mjs');
  for (const args of [['code', 'sharedname', '--clean-room'], ['lines', 'vendor/closed/voice.cpp', '--clean-room']]) {
    const run = spawnSync(process.execPath, [q, ...args], { cwd: root, encoding: 'utf8', windowsHide: true, env: { ...process.env, CLAUDE_KIT_Q_SERVER: 'off' } });
    const out = run.stdout + run.stderr;
    shut(out);
    assert.match(out, /clean room:/);
  }
});

await test('without the switch the answer is unchanged', async () => {
  const out = await answer('code', ['sharedname']);
  assert.ok(out.includes('vendor/closed/voice.cpp'), out);
  assert.ok(!out.includes('clean room'), out);
  assert.ok(linesRows(['vendor/closed/voice.cpp'], root).some((r) => String(r.text).includes('SECRET')));
});

console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
