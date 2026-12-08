#!/usr/bin/env node
// q reads files at a git revision and counts lines (KIT-T1834): `q code <text> --rev <rev> [--path …]` searches the committed
// files while another writer edits the tree, `q lines <file…> [--rev <rev>] [--range A-B | --range -N | --count]` reads a line range or
// counts lines, a log outside every repo included. Read-only: no checkout, index or working-copy change.
// Run: node scripts/q-rev.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const Q = join(dirname(fileURLToPath(import.meta.url)), 'q.mjs');
const tmp = mkdtempSync(join(tmpdir(), 'q-rev-test-'));
const repo = join(tmp, 'repo');
const outside = join(tmp, 'outside');
const env = { ...process.env, CLAUDE_KIT_CODE_INDEX_DIR: join(tmp, 'cache'), CLAUDE_KIT_BUG_STORE: join(tmp, 'no-kit-store'), CLAUDE_KIT_CACHE_DIR: join(tmp, 'cache2') };

let pass = 0;
let fail = 0;
function test(name, fn) {
  try { fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message.split('\n').slice(0, 6).join('\n        ')}`); }
}
const q = (...args) => spawnSync(process.execPath, [Q, ...args], { cwd: repo, env, encoding: 'utf8' });
const out = (...args) => { const r = q(...args); return `${r.stdout}${r.stderr}`; };
const git = (...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'core.autocrlf=false', ...args], { cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
const put = (rel, text, base = repo) => { mkdirSync(dirname(join(base, rel)), { recursive: true }); writeFileSync(join(base, rel), text); };

mkdirSync(repo, { recursive: true });
git('init', '-q');
put('package.json', '{}\n');
put('src/a.cc', 'alpha_one\nline two\nline three\nline four\nline five\n');
put('docs/b.txt', 'alpha_one in docs\n');
git('add', '-A');
git('commit', '-q', '-m', 'first');
put('src/a.cc', 'gamma_three\nline two\nline three\nline four\nline five\n');
git('add', '-A');
git('commit', '-q', '-m', 'second');
put('src/a.cc', 'beta_two\nline two\n');
put('log/run.txt', 'x\ny\nz', outside);
put('log/tidy.txt', 'one\ntwo\n', outside);
const before = git('status', '--porcelain');

try {
  test('q code --rev finds text that only an older commit holds, with the revision on each hit', () => {
    const text = out('code', 'alpha_one', '--rev', 'HEAD~1');
    assert.match(text, /src\/a\.cc@HEAD~1:1\s+alpha_one/, text);
    assert.match(text, /docs\/b\.txt@HEAD~1:1/, text);
  });

  test('--rev HEAD sees the committed file, not the working-copy edit another writer holds', () => {
    assert.match(out('code', 'gamma_three', '--rev', 'HEAD'), /src\/a\.cc@HEAD:1/);
    assert.doesNotMatch(out('code', 'beta_two', '--rev', 'HEAD'), /a\.cc@HEAD/);
  });

  test('control: without --rev the same search reads the working copy', () => {
    assert.match(out('code', 'beta_two'), /src\/a\.cc:1/);
    assert.doesNotMatch(out('code', 'alpha_one'), /src\/a\.cc/);
  });

  test('several --path values, a file and a directory, narrow the revision search', () => {
    const text = out('code', 'alpha_one', '--rev', 'HEAD~1', '--path', 'src/a.cc', '--path', 'docs');
    assert.match(text, /src\/a\.cc@HEAD~1:1/);
    assert.match(text, /docs\/b\.txt@HEAD~1:1/);
    const one = out('code', 'alpha_one', '--rev', 'HEAD~1', '--path', 'docs/b.txt');
    assert.doesNotMatch(one, /src\/a\.cc/);
  });

  test('-l and -c answer as they do on the index', () => {
    assert.match(out('code', 'line', '--rev', 'HEAD', '-l'), /src\/a\.cc/);
    assert.match(out('code', 'line', '--rev', 'HEAD', '-c', '--path', 'src/a.cc'), /src\/a\.cc\S*\s+4/);
  });

  test('a miss says which revision it searched, and an unknown revision is named', () => {
    assert.match(out('code', 'zz_nowhere_zz', '--rev', 'HEAD'), /searched \d+ files? .*HEAD/);
    assert.match(out('code', 'alpha_one', '--rev', 'no-such-rev'), /unknown revision 'no-such-rev'/);
  });

  test('--rev answers q code only', () => {
    assert.match(out('file', 'a.cc', '--rev', 'HEAD'), /--rev works with q code only/);
  });

  test('q lines --range reads a line range of a file at a revision', () => {
    const text = out('lines', 'src/a.cc', '--rev', 'HEAD~1', '--range', '2-3');
    assert.match(text, /src\/a\.cc@HEAD~1/);
    assert.match(text, /^2\s+line two$/m, text);
    assert.match(text, /^3\s+line three$/m, text);
    assert.doesNotMatch(text, /^1\s/m);
    assert.doesNotMatch(text, /^4\s/m);
  });

  test('q lines --range -N reads the last N lines, and a range without an end reads to the end', () => {
    const tail = out('lines', 'src/a.cc', '--rev', 'HEAD', '--range', '-2');
    assert.match(tail, /^4\s+line four$/m, tail);
    assert.match(tail, /^5\s+line five$/m, tail);
    assert.doesNotMatch(tail, /^3\s/m);
    assert.match(out('lines', 'src/a.cc', '--rev', 'HEAD', '--range', '5-'), /^5\s+line five$/m);
  });

  test('q lines --count counts several files, at a revision or in the working copy, a log outside every repo included', () => {
    const text = out('lines', 'src/a.cc', 'docs/b.txt', '--rev', 'HEAD', '--count');
    assert.match(text, /src\/a\.cc@HEAD\s+5/, text);
    assert.match(text, /docs\/b\.txt@HEAD\s+1/, text);
    assert.match(out('lines', 'src/a.cc', '--count'), /src\/a\.cc\s+2/);
    const log = out('lines', join(outside, 'log', 'run.txt'), join(outside, 'log', 'tidy.txt'), '--count');
    assert.match(log, /run\.txt\s+3/, log);
    assert.match(log, /tidy\.txt\s+2/, log);
  });

  test('q lines with no range reads from the top and says how much is left when it stops at --limit', () => {
    const text = out('lines', 'src/a.cc', '--rev', 'HEAD', '--limit', '2');
    assert.match(text, /^1\s+gamma_three$/m, text);
    assert.match(text, /^2\s+line two$/m, text);
    assert.doesNotMatch(text, /^3\s/m);
    assert.match(text, /3 more lines.*--range 3-/, text);
  });

  test('q lines names a missing file, a path the revision lacks and an unknown revision', () => {
    assert.match(out('lines', 'src/none.cc', '--count'), /src\/none\.cc: not found/);
    assert.match(out('lines', 'src/none.cc', '--rev', 'HEAD', '--count'), /src\/none\.cc: not in HEAD/);
    assert.match(out('lines', 'src/a.cc', '--rev', 'no-such-rev', '--count'), /unknown revision 'no-such-rev'/);
  });

  test('q --help and q lines --help list the new forms', () => {
    assert.match(out('--help'), /--rev <rev>/);
    assert.match(out('lines', '--help'), /--range/);
  });

  test('read-only: the working copy and the repository status are as they were', () => {
    assert.equal(git('status', '--porcelain'), before);
    assert.equal(readFileSync(join(repo, 'src', 'a.cc'), 'utf8'), 'beta_two\nline two\n');
  });
} finally {
  try { rmSync(tmp, { recursive: true, force: true }); } catch { /* the index database may still be open */ }
}

console.log(`\nq-rev: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
