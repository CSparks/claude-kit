// Tests for code-index-roots.mjs and code-index-sweep.mjs (KIT-T2308). No index is written for a
// temporary folder; the sweep removes the index of a gone or temporary folder and keeps every other.
// The "project" is a fixture: the child processes get a temp folder of their own that does not hold it.
// Run: node scripts/code-index-sweep.test.mjs

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { indexKey, isTemporaryRoot, resolveKey } from './code-index-roots.mjs';
import { compact, maybeSweep, planSweep, report, runSweep } from './code-index-sweep.mjs';
import { clearDeadBarriers } from './q-server-session.mjs';

const WINDOWS = process.platform === 'win32';
const LIB = pathToFileURL(join(dirname(fileURLToPath(import.meta.url)), 'code-index.mjs')).href;
const base = mkdtempSync(join(tmpdir(), 'ci-sweep-'));
const DAY_MS = 24 * 60 * 60 * 1000;
let passed = 0;
let failed = 0;
function check(name, ok, detail = '') {
  if (ok) { passed++; console.log(`  ok    ${name}`); }
  else { failed++; console.log(`  FAIL  ${name} ${detail}`); }
}

const fixture = (name) => {
  const dir = join(base, name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'a.mjs'), 'export function sweepMarker() {}\n');
  return dir;
};

// Refresh `root` in a child with its own home and temp folder and no index folder override: the files left in its cache.
function indexInHome(name, root) {
  const home = fixture(name);
  const own = fixture(`${name}-temp`);
  const env = { ...process.env, HOME: home, USERPROFILE: home, TEMP: own, TMP: own, TMPDIR: own };
  delete env.CLAUDE_KIT_CODE_INDEX_DIR;
  const code = `const m = await import(${JSON.stringify(LIB)});`
    + `const i = await m.refreshIndex(${JSON.stringify(root)}); console.log(i.total, Boolean(i.handle)); i.handle?.close();`;
  const out = execFileSync(process.execPath, ['--input-type=module', '-e', code], { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  const cache = join(home, '.claude', 'cache', 'code-index');
  return { out, files: existsSync(cache) ? readdirSync(cache) : [], own };
}

async function noIndexForTemporary() {
  const inner = fixture('home-t-temp/inside');
  const scratch = indexInHome('home-t', inner);
  check('a temporary folder is searched by reading its files', scratch.out === '1 false', scratch.out);
  check('a temporary folder leaves no index file behind', scratch.files.length === 0, scratch.files.join());

  // Elsewhere than the child's temp folder; on posix /tmp always counts, so the control needs Windows.
  if (WINDOWS) {
    const env = { ...process.env, TEMP: fixture('elsewhere') };
    check('the fixture project is outside the child temp folder', !isTemporaryRoot(fixture('project'), [env.TEMP]));
  }
  const long = fixture('home-s-temp/a long folder name');
  if (WINDOWS) {
    const short = execFileSync('cmd', ['/d', '/s', '/c', `for %I in ("${long}") do @echo %~sI`], { encoding: 'utf8', windowsVerbatimArguments: true }).trim();
    const viaShort = indexInHome('home-s', short);
    check('a short-name temp path leaves no index file', viaShort.files.length === 0, `${short} ${viaShort.files.join()}`);
    check('a short-name path counts as temporary', isTemporaryRoot(short), short);
  }
  const link = join(base, 'junction');
  symlinkSync(inner, link, 'junction');
  check('a junction into temp counts as temporary', isTemporaryRoot(link));
  check('a kit verify folder counts as temporary', isTemporaryRoot(join(base, '.kit-verify-abc123-1'), []));
  check('a key resolves to its folder', resolveKey(indexKey(inner)).status === 'exists', JSON.stringify(resolveKey(indexKey(inner))));
}

async function sweep() {
  const cache = join(base, 'cache');
  process.env.CLAUDE_KIT_CODE_INDEX_DIR = cache;
  const { refreshIndex, indexDbPath } = await import('./code-index.mjs');
  const [temp, gone, live] = ['temp-project', 'gone-project', 'live-project'].map(fixture);
  for (const root of [temp, gone, live]) (await refreshIndex(root)).handle.close();
  const nameOf = (root) => indexDbPath(root).slice(cache.length + 1);
  const [tempName, goneName, liveName] = [temp, gone, live].map(nameOf);
  rmSync(gone, { recursive: true });

  const { DatabaseSync } = await import('node:sqlite');
  const absent = [...'QRSTUVWXYZ'].find((d) => !existsSync(`${d}:\\`));
  const unreachable = WINDOWS && absent ? `${absent.toLowerCase()}--nowhere-project.db` : null;
  if (unreachable) {
    const db = new DatabaseSync(join(cache, unreachable));
    db.exec('CREATE TABLE files (id); CREATE TABLE content (body); CREATE TABLE symbols (name); CREATE TABLE meta (key TEXT, value TEXT)');
    db.close();
  }
  writeFileSync(join(cache, 'c--nobody-wrote-this.db'), 'some other file');
  writeFileSync(join(cache, 'notes.txt'), 'keep');
  writeFileSync(join(cache, 'c--deleted-halfway.db-wal'), 'left behind');
  utimesSync(join(cache, liveName), new Date(0), new Date(0));
  (await refreshIndex(live)).handle.close();
  check('a search marks its index as used', statSync(join(cache, liveName)).mtimeMs > 0 && Date.now() - statSync(join(cache, liveName)).mtimeMs < DAY_MS);

  const temps = [temp];
  const plan = await planSweep(cache, { temps });
  const why = (name) => plan.find((r) => r.name === name)?.why;
  check('plan: a gone folder is removed', why(goneName) === 'folder gone', why(goneName));
  check('plan: a temporary folder that still exists is removed', why(tempName) === 'temporary folder', why(tempName));
  check('plan: a live project is kept', why(liveName) === 'live', why(liveName));
  if (unreachable) check('plan: an unreachable drive is kept', why(unreachable) === 'folder unreachable', why(unreachable));
  check('plan deletes nothing', existsSync(join(cache, goneName)) && existsSync(join(cache, tempName)));
  check('plan: a side file without its index is removed', why('c--deleted-halfway.db-wal') === 'left by an interrupted delete');
  const byName = await planSweep(cache, { temps, namesOnly: true });
  check('names alone find the gone folder', byName.find((r) => r.name === goneName)?.why === 'folder gone');
  const later = report(plan, { now: Date.now() + 30 * DAY_MS }).join('\n');
  check('a long-idle project is listed and kept', /keep .*  live  /.test(later) && /listed only\): [1-9]/.test(later), later);

  const swept = await runSweep(cache, { temps, minBytes: 0 });
  const left = readdirSync(cache);
  check('run: the gone and temporary indexes are deleted', !left.includes(goneName) && !left.includes(tempName), left.join());
  const after = await refreshIndex(live);
  check('run: the live index stays and still answers', left.includes(liveName) && after.total === 1);
  after.handle.close();
  check('run: an unreachable drive\'s index stays', !unreachable || left.includes(unreachable));
  check('run: files the index did not make stay', left.includes('notes.txt') && left.includes('c--nobody-wrote-this.db'));
  check('run: the live index was compacted', swept.compacted.some((r) => r.name === liveName), JSON.stringify(swept.compacted));

  const bloated = join(cache, liveName);
  const writer = new DatabaseSync(bloated);
  writer.exec('CREATE TABLE filler (b BLOB); INSERT INTO filler VALUES (zeroblob(5000000)); DROP TABLE filler; PRAGMA wal_checkpoint(TRUNCATE)');
  writer.close();
  const done = await compact(bloated, { minBytes: 0 });
  check('compaction gives spare space back', done && done.before - done.after > 4_000_000, JSON.stringify(done));
  check('an index under the size floor is left alone', (await compact(bloated, { minBytes: 1e12 })) === null);
  check('a compact index is left alone inside the week', (await compact(bloated, { minBytes: 0 })) === null);

  const gitDir = fixture('git-dir');
  const dead = execFileSync(process.execPath, ['-p', 'process.pid'], { encoding: 'utf8' }).trim();
  const [deadFile, liveFile] = [`ckq-barrier-${dead}-1`, `ckq-barrier-${process.pid}-1`];
  for (const f of [deadFile, liveFile]) writeFileSync(join(gitDir, f), '');
  clearDeadBarriers(gitDir);
  check('a dead server\'s barrier file goes, a live one\'s stays', !existsSync(join(gitDir, deadFile)) && existsSync(join(gitDir, liveFile)));

  let starts = 0;
  const start = () => { starts++; };
  const now = Date.now();
  const due = { dir: cache, env: {}, start, sealed: true };
  maybeSweep({ ...due, now });
  maybeSweep({ ...due, now: now + 1000 });
  maybeSweep({ ...due, now: now + 2 * DAY_MS, env: { CLAUDE_KIT_CODE_INDEX_DIR: cache } });
  check('a sweep starts at most once a day, never under an index-folder override', starts === 1, String(starts));
  maybeSweep({ dir: cache, env: {}, start, now: now + 2 * DAY_MS });
  check('a checkout never starts a sweep', starts === 1, String(starts));
}

try {
  await noIndexForTemporary();
  await sweep();
} finally {
  try { rmSync(base, { recursive: true, force: true }); } catch { /* still open: left in temp */ }
}

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
