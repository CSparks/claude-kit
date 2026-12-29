#!/usr/bin/env node
// build-sweep-linked.test.mjs — the sweep prunes a primary target's debug/release folder link and follows no other link (KIT-T2223).
// Run: node scripts/build-sweep-linked.test.mjs

import assert from 'node:assert/strict';
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, sep } from 'node:path';
import { findBuildDirs } from './build-sweep/discover.mjs';
import { QUIET, limits } from './build-sweep/fixture.mjs';
import { sweep } from './build-sweep/sweep.mjs';

// A cap everything is over; what a build used in the last hours stays all the same.
const TIGHT_CAP = 1;
const DAY = 86400000;
const NOW = Date.now();
const OLD = 'aaaaaaaaaaaaaaaa';
const NEW = 'bbbbbbbbbbbbbbbb';
const BODY = 'xxxx';
let passed = 0;
const ok = (name, cond) => { assert.ok(cond, name); passed += 1; };
const same = (name, actual, expected) => { assert.deepEqual(actual, expected, name); passed += 1; };

const aged = (path, ageDays) => {
  const t = new Date(NOW - ageDays * DAY);
  utimesSync(path, t, t);
};
const put = (path, ageDays = 0) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, BODY);
  aged(path, ageDays);
};
const link = (to, at) => {
  mkdirSync(dirname(at), { recursive: true });
  symlinkSync(to, at, 'junction');
};
// Two generations of one crate: one file in deps/, one in .fingerprint/ and one in build/ each.
const profile = (dir) => {
  for (const [hash, age] of [[OLD, 30], [NEW, 0]]) {
    put(join(dir, 'deps', `libserde-${hash}.rlib`), age);
    put(join(dir, '.fingerprint', `serde-${hash}`, 'lib-serde'), age);
    put(join(dir, 'build', `serde-${hash}`, 'output'), age);
    aged(join(dir, '.fingerprint', `serde-${hash}`), age);
    aged(join(dir, 'build', `serde-${hash}`), age);
  }
  return dir;
};
const oldOf = (dir) => join(dir, 'deps', `libserde-${OLD}.rlib`);
const newOf = (dir) => join(dir, 'deps', `libserde-${NEW}.rlib`);
const filesUnder = (dir) => readdirSync(dir, { withFileTypes: true, recursive: true })
  .filter((e) => e.isFile()).map((e) => relative(dir, join(e.parentPath, e.name)).split(sep).join('/')).sort();
const isLink = (path) => lstatSync(path).isSymbolicLink();
const found = (root) => findBuildDirs(root).flatMap((b) => b.profiles.map((p) => relative(root, p).split(sep).join('/'))).sort();

const temp = realpathSync.native(mkdtempSync(join(tmpdir(), 'sweep-linked-')));
process.env.CLAUDE_KIT_SWEEP_HOME = join(temp, 'home');
const root = join(temp, 'dev');
const quiet = { roots: [root], walk: true, cfg: limits(TIGHT_CAP), holds: [], system: QUIET };
const away = join(temp, 'other-drive');
const R = (...p) => join(root, ...p);
const A = (...p) => join(away, ...p);
const crate = (...p) => put(R(...p, 'Cargo.toml'));

// app: target/debug is a link to the other drive
crate('app');
const moved = profile(A('app', 'debug'));
put(join(moved, 'game.exe'));
put(join(moved, 'examples', `demo-${OLD}.exe`), 30);
link(moved, R('app', 'target', 'debug'));

// 1. discovery follows it
same('a primary target whose debug folder is a link has that profile', found(root), ['app/target/debug']);

// 2 + 3. clear through the link; a running build defers; sizes are the linked folder's
const before = filesUnder(moved);
const running = (name, cmd) => ({ system: { ...QUIET, processes: () => [{ pid: 7, name, exe: '', cmd }] } });
const defers = (receipt, why) => receipt.removed === 0 && receipt.skipped.some((s) => s.dir.endsWith('app/target') && why.test(s.reason));
const busy = await sweep({ ...quiet, ...running('cargo.exe', `cargo build --manifest-path ${R('app', 'Cargo.toml').split(sep).join('/').toLowerCase()}`) });
ok('a build running in the repo defers it', defers(busy, /cargo is running/));
same('the deferred linked folder is untouched', filesUnder(moved), before);
const byRealPath = await sweep({ ...quiet, ...running('rustc.exe', `rustc --out-dir ${join(moved, 'deps').split(sep).join('/').toLowerCase()}`) });
ok('a rustc naming only the linked folder\'s real path defers it', defers(byRealPath, /rustc is running/));

// Fingerprint records are part of no size.
const sized = before.filter((f) => !f.startsWith('.fingerprint/')).length * BODY.length;
const held = await sweep({ ...quiet, holds: [{ dir: R('app', 'target'), reason: 'kept', date: '2026-12-23' }] });
same('a held target is reported with the size of the linked folder', held.held.map((h) => h.bytes), [sized]);

const dry = await sweep({ ...quiet, dryRun: true });
same('a dry run touches nothing', filesUnder(moved), before);
const real = await sweep(quiet);
const gone = [`.fingerprint/serde-${OLD}/lib-serde`, `build/serde-${OLD}/output`, `deps/libserde-${OLD}.rlib`, `examples/demo-${OLD}.exe`];
same('only the unit used longest ago goes, the one just built stays',before.filter((f) => !filesUnder(moved).includes(f)), gone);
same('the receipt counts the bytes removed from the linked folder', [real.bytes, dry.bytes], [(gone.length - 1) * BODY.length, (gone.length - 1) * BODY.length]);
ok('the link is still the same link', isLink(R('app', 'target', 'debug')) && realpathSync.native(R('app', 'target', 'debug')) === moved);

// 3. every other link stays unfollowed; each repo also has a real release folder that must still be pruned
const kept = [];
const neighbour = (name) => {
  crate(name);
  return profile(R(name, 'target', 'release'));
};
const releases = ['dangling', 'loop', 'into-source', 'into-checkout', 'inner'].map(neighbour);

link(A('nowhere'), R('dangling', 'target', 'debug'));

link(R('loop', 'target', 'spare'), R('loop', 'target', 'debug'));
link(R('loop', 'target', 'debug'), R('loop', 'target', 'spare'));

const sourceTree = profile(A('source-tree'));
put(join(sourceTree, 'Cargo.toml'));
link(sourceTree, R('into-source', 'target', 'debug'));
kept.push(sourceTree);

put(A('checkout', '.git', 'HEAD'));
const inCheckout = profile(A('checkout', 'assets', 'pack'));
link(inCheckout, R('into-checkout', 'target', 'debug'));
kept.push(inCheckout);

// a followed folder whose deps/ is itself a link elsewhere
const elsewhere = profile(A('elsewhere'));
put(A('inner', 'debug', '.fingerprint', 'keep'));
link(join(elsewhere, 'deps'), A('inner', 'debug', 'deps'));
link(A('inner', 'debug'), R('inner', 'target', 'debug'));
kept.push(elsewhere);

// links that are not a primary target's profile folder: a lane's, a triple's, a source tree's
crate('other');
profile(R('other', 'target', 'debug'));
const laneLinked = profile(A('lane-debug'));
profile(R('other', 'target-lanes', 'one', 'release'));
put(R('other', 'target-lanes', 'one', 'CACHEDIR.TAG'));
writeFileSync(R('other', 'target-lanes', 'one', 'CACHEDIR.TAG'), 'Signature: 8a477f597d28d172789f06886806bc55\n');
link(laneLinked, R('other', 'target-lanes', 'one', 'debug'));
const tripleLinked = profile(A('triple-debug'));
link(tripleLinked, R('other', 'target', 'x86_64-pc-windows-msvc', 'debug'));
const vendored = profile(A('vendored', 'target', 'debug'));
put(A('vendored', 'Cargo.toml'));
link(A('vendored'), R('other', 'vendor'));
kept.push(laneLinked, tripleLinked, vendored);

same('only real folders and the followable link are profiles', found(root), [
  'app/target/debug', 'dangling/target/release', 'into-checkout/target/release', 'into-source/target/release',
  'inner/target/debug', 'inner/target/release', 'loop/target/release', 'other/target-lanes/one/release', 'other/target/debug',
].sort());
const all = await sweep(quiet);
ok('the sweep finishes with no failure and no skipped repo', all.failed === 0 && all.skipped.length === 0);
ok('the real release folders beside the refused links are pruned', releases.every((r) => !existsSync(oldOf(r)) && existsSync(newOf(r))));
ok('nothing behind a refused link is pruned', kept.every((k) => existsSync(oldOf(k))));
ok('the dangling and looping links are left in place', isLink(R('dangling', 'target', 'debug')) && isLink(R('loop', 'target', 'debug')));

rmSync(temp, { recursive: true, force: true });
console.log(`build-sweep-linked: ${passed} passed, 0 failed`);
