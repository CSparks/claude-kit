#!/usr/bin/env node
// build-sweep.test.mjs — what the sweep deletes and what it never does, on fixture trees (KIT-T636, KIT-T911, KIT-T1689, KIT-T2267).
// Run: node scripts/build-sweep.test.mjs

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, linkSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findBuildDirs } from './build-sweep/discover.mjs';
import { QUIET, aged, buildFolder, limits, listing, put, scratch, session, unit } from './build-sweep/fixture.mjs';
import { parseName } from './build-sweep/generations.mjs';
import { inventory } from './build-sweep/inventory.mjs';
import { removeItem } from './build-sweep/prune.mjs';
import { formatReceipt, lastReceipt } from './build-sweep/receipt.mjs';
import { sweep } from './build-sweep/sweep.mjs';

const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), 'build-sweep.mjs');
const H = { a: 'aaaaaaaaaaaaaaaa', b: 'bbbbbbbbbbbbbbbb', c: 'cccccccccccccccc', d: 'dddddddddddddddd', e: 'eeeeeeeeeeeeeeee' };
const ROOMY = limits(2 ** 40);
const FULL = limits(1);
let passed = 0;
const ok = (name, cond) => { assert.ok(cond, name); passed += 1; };
const same = (name, actual, expected) => { assert.deepEqual(actual, expected, name); passed += 1; };
const gone = (before, after) => before.filter((f) => !after.includes(f));

same('artifact name', parseName(`libserde-${H.a}.rlib`), { crate: 'serde', hash: H.a });
same('crate containing lib keeps its name', parseName(`liblibc-${H.a}.rlib`), { crate: 'libc', hash: H.a });
same('unhashed name is not an artifact', parseName('libfoo.rlib'), null);

// 1. the census: one project holding everything that must stay, cleared under a cap that wants everything gone
{
  const s = scratch('sweep-census');
  put(s.at('game', 'Cargo.toml'), 1);
  put(s.at('game', 'src', `lib-${H.a}.rs`), 90);
  const target = s.at('game', 'target');
  const debug = buildFolder(target);
  unit(debug, { pkg: 'serde', unit: 'lib-serde', hash: H.a, ageDays: 5 });
  unit(debug, { pkg: 'game', unit: 'test-lib-game', hash: H.b, ageDays: 5, files: [`game-${H.b}.exe`, `game-${H.b}.pdb`, `game-${H.b}.d`] });
  unit(debug, { pkg: 'demo', unit: 'example-demo', hash: H.c, ageDays: 5, files: [] });
  put(join(debug, 'examples', `demo-${H.c}.exe`), 5);
  put(join(debug, 'build', `serde-${H.a}`, 'output'), 5);
  session(debug, 'game-1a2b3c4d5e6f7', 5);
  const mustStay = [
    ['debug', 'close-probe-1.exe'], ['debug', 'close-probe-1-crash.log'], ['debug', `close-probe-${H.d}.exe`], ['debug', 'game.exe'],
    ['debug', 'deps', 'editor.exe'], ['debug', 'deps', `stray-${H.d}.exe`], ['debug', 'examples', `hand-${H.d}.exe`], ['debug', 'build', `hand-${H.d}`, 'notes.txt'],
    ['debug', 'incremental', 'notes', 'readme.txt'], ['debug', 'my-shots', 'a.png'],
    ['shots', 'a.png'], ['pose-review', 'b.png'], ['sweep', 'c.log'], ['debug-old-on-D', 'deps', `libold-${H.a}.rlib`], ['debug-old-on-D', '.fingerprint', `old-${H.a}`, 'lib-old'],
  ];
  for (const parts of mustStay) put(join(target, ...parts), 400);
  const before = listing(s.at());
  const receipt = await sweep({ roots: [s.root], cfg: limits(1), holds: [], system: QUIET });
  const left = listing(s.at());
  same('census: exactly the recorded cargo output goes', gone(before, left), [
    `debug/.fingerprint/demo-${H.c}/example-demo`, `debug/.fingerprint/demo-${H.c}/invoked.timestamp`, `debug/.fingerprint/game-${H.b}/invoked.timestamp`, `debug/.fingerprint/game-${H.b}/test-lib-game`,
    `debug/.fingerprint/serde-${H.a}/invoked.timestamp`, `debug/.fingerprint/serde-${H.a}/lib-serde`, `debug/build/serde-${H.a}/output`, `debug/deps/game-${H.b}.d`, `debug/deps/game-${H.b}.exe`, `debug/deps/game-${H.b}.pdb`,
    `debug/deps/libserde-${H.a}.rlib`, `debug/examples/demo-${H.c}.exe`, 'debug/incremental/game-1a2b3c4d5e6f7/s-1-abc/dep-graph.bin',
  ].map((f) => `game/target/${f}`).sort());
  ok('census: every file that must stay is there', mustStay.every((parts) => existsSync(join(target, ...parts))));
  ok('census: the source of the project is untouched', existsSync(s.at('game', 'src', `lib-${H.a}.rs`)));
  ok('the receipt counts what went and says what was kept', receipt.removed === 4 && receipt.failed === 0 && receipt.kept[0].count > 5);
  s.remove();
}

// 2. a newer sibling is no reason to delete; last use decides, by the record cargo reads on every build
{
  const s = scratch('sweep-use');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  unit(debug, { pkg: 'syn', unit: 'lib-syn', hash: H.a, ageDays: 40, readDays: 1 });
  unit(debug, { pkg: 'syn', unit: 'lib-syn', hash: H.b, ageDays: 2 });
  unit(debug, { pkg: 'rand', unit: 'lib-rand', hash: H.c, ageDays: 40 });
  const before = listing(debug);
  // A cap one unit over its lower target.
  const tight = limits(250);
  const reported = await sweep({ roots: [s.root], cfg: { ...tight, mode: 'report' }, holds: [], system: QUIET });
  same('with the switch off nothing is deleted', listing(debug), before);
  ok('with the switch off the receipt lists what would go, with paths', reported.dryRun && reported.removed === 1 && reported.drives[0].items[0].paths.length === 2);
  const dry = await sweep({ roots: [s.root], cfg: tight, dryRun: true, holds: [], system: QUIET });
  same('a dry run deletes nothing', listing(debug), before);
  const real = await sweep({ roots: [s.root], cfg: tight, holds: [], system: QUIET });
  ok('the real run removes what the dry run said', real.removed === dry.removed && real.bytes === dry.bytes);
  same('only the unit used longest ago goes; the old unit a build read yesterday stays beside its newer sibling', gone(before, listing(debug)), [
    `.fingerprint/rand-${H.c}/invoked.timestamp`, `.fingerprint/rand-${H.c}/lib-rand`, `deps/librand-${H.c}.rlib`]);
  const again = await sweep({ roots: [s.root], cfg: tight, holds: [], system: QUIET });
  ok('a second run finds nothing more', again.removed === 0);
  s.remove();
}

// 3. over the cap: least recently used first, to the lower target, and not again until the cap is passed
{
  const s = scratch('sweep-cap');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  const ages = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
  for (const age of ages) unit(debug, { pkg: `crate${age}`, unit: 'lib-x', hash: H.a.slice(2) + String(age).padStart(2, '0'), ageDays: age, bytes: 10000 });
  const cfg = limits(90000);
  const unread = await sweep({ roots: [s.root], cfg: { ...cfg, mode: 'report' }, holds: [], idle: false, system: { ...QUIET, processes: () => assert.fail('scanned') } });
  ok('a check that may not delete only measures: no process scan, no candidates', unread.drives[0].need > 0 && unread.removed === 0 && unread.drives[0].clearable === undefined);
  await sweep({ roots: [s.root], cfg, holds: [], idle: false, system: QUIET });
  const kept = ages.filter((age) => existsSync(join(debug, 'deps', `libcrate${age}-${H.a.slice(2)}${String(age).padStart(2, '0')}.rlib`)));
  same('the oldest use goes first and the clearing stops at the lower target', kept, [1, 2, 3, 4, 5, 6, 7]);
  const settled = await sweep({ roots: [s.root], cfg, holds: [], idle: false, system: QUIET });
  ok('under the cap again, nothing more goes', settled.removed === 0 && settled.drives[0].need === 0);
  s.remove();
}

// 4. held, unverified and in-use folders are left; a build in one project does not stop the others
{
  const s = scratch('sweep-busy');
  const make = (name) => {
    put(s.at(name, 'Cargo.toml'), 1);
    const debug = buildFolder(s.at(name, 'target'));
    unit(debug, { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
    return debug;
  };
  const names = ['held', 'slot', 'rustc', 'cargo', 'locked', 'broker', 'taken', 'free'];
  const debug = Object.fromEntries(names.map((n) => [n, make(n)]));
  const stray = s.at('stray-build', 'debug');
  unit(stray, { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
  put(s.at('broker', 'target', 'broker', 'broker.lock'), 0);
  writeFileSync(s.at('broker', 'target', 'broker', 'broker.lock'), JSON.stringify({ pid: process.pid, host: hostname() }));
  const process1 = (name, cmd) => ({ pid: 7, name, exe: '', cmd });
  const system = {
    ...QUIET,
    processes: () => [
      process1('rustc.exe', `rustc --crate-name x --out-dir "${join(debug.rustc, 'deps')}" -C opt`), process1('cargo.exe', `cargo check --manifest-path ${s.at('cargo', 'Cargo.toml')}`),
      process1('cargo.exe', 'cargo build'),
    ],
    budgetHolds: () => [{ pid: 9, cwd: s.at('elsewhere'), targetDir: s.at('slot', 'target') }],
    lockedNow: (p) => p === debug.locked,
    lock: async (p) => (p === debug.taken ? null : { release: async () => {} }),
  };
  const receipt = await sweep({ roots: [s.root], cfg: FULL, holds: [{ dir: s.at('held', 'target'), reason: 'waiting', date: '2026-11-09' }], system });
  const swept = names.filter((n) => !existsSync(join(debug[n], 'deps', `libx-${H.a}.rlib`)));
  same('only the project nothing uses is cleared, although a cargo of unknown owner runs', swept, ['free']);
  const why = Object.fromEntries(receipt.skipped.map((k) => [k.dir.split('/').at(-2), k.reason]));
  ok('each folder in use says why', /pid 9/.test(why.slot) && /rustc is running/.test(why.rustc) && /cargo is running/.test(why.cargo) && /compiling/.test(why.locked) && /broker/.test(why.broker) && /lock/.test(why.taken));
  ok('the held folder is reported with its size, reason and date', receipt.held.length === 1 && receipt.held[0].bytes > 0 && formatReceipt(receipt).some((l) => /^on hold, never touched: .*held\/target .*waiting, 2026-11-09/.test(l)));
  ok('an unsigned folder is reported, never cleared', receipt.unverifiedDirs.length === 1 && existsSync(join(stray, 'deps', `libx-${H.a}.rlib`)));

  for (const [what, broken] of [['process list', { processes: () => null }], ['build budget', { budgetHolds: () => null }]]) {
    unit(debug.free, { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
    const blind = await sweep({ roots: [s.root], cfg: FULL, holds: [], system: { ...QUIET, ...broken } });
    ok(`an unreadable ${what} deletes nothing and says so`, blind.removed === 0 && existsSync(join(debug.free, 'deps', `libx-${H.a}.rlib`)) && blind.skipped.every((k) => k.reason.includes(what)));
  }
  s.remove();
}

// 5. a build that arrives during a clearing ends it, and what was used since the plan stays
{
  const s = scratch('sweep-race');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  const lib = (hash) => join(debug, 'deps', `libx-${hash}.rlib`);
  const fill = () => [H.a, H.b, H.c].forEach((hash, i) => unit(debug, { pkg: 'x', unit: 'lib-x', hash, ageDays: 40 - i }));
  fill();
  let released = 0;
  const lock = async () => ({ release: async () => { released += 1; } });
  const arriving = { ...QUIET, lock, budgetHolds: () => (existsSync(lib(H.a)) ? [] : [{ pid: 9, targetDir: s.at('app', 'target') }]) };
  const cut = await sweep({ roots: [s.root], cfg: FULL, holds: [], system: arriving });
  ok('the clearing stops after the item in hand', cut.removed === 1 && !existsSync(lib(H.a)) && existsSync(lib(H.b)) && existsSync(lib(H.c)));
  ok('cargo\'s lock is given back', released === 1);
  fill();
  const readMeanwhile = { ...QUIET, lock: async () => { aged(join(debug, '.fingerprint', `x-${H.b}`, 'lib-x'), 39, 0); return { release: async () => {} }; } };
  await sweep({ roots: [s.root], cfg: FULL, holds: [], system: readMeanwhile });
  ok('a unit a build read after the plan stays, the others go', existsSync(lib(H.b)) && !existsSync(lib(H.a)) && !existsSync(lib(H.c)));
  s.remove();
}

// 6. a program running out of the folder keeps its file and the shared libraries
{
  const s = scratch('sweep-running');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  unit(debug, { pkg: 'app', unit: 'test-lib-app', hash: H.a, ageDays: 30, files: [`app-${H.a}.exe`] });
  unit(debug, { pkg: 'dylib', unit: 'lib-dylib', hash: H.b, ageDays: 30, files: [`dylib-${H.b}.dll`] });
  unit(debug, { pkg: 'x', unit: 'lib-x', hash: H.c, ageDays: 30 });
  const running = { ...QUIET, processes: () => [{ pid: 4, name: `app-${H.a}.exe`, exe: join(debug, 'deps', `app-${H.a}.exe`), cmd: '' }] };
  await sweep({ roots: [s.root], cfg: FULL, holds: [], system: running });
  same('the running program and the library stay, the rest goes', listing(join(debug, 'deps')), [`app-${H.a}.exe`, `dylib-${H.b}.dll`]);
  s.remove();
}

// 7. whole idle folders: never a primary target, a tracked one, one with source in it, or one with a fresh file deep inside
{
  const s = scratch('sweep-whole');
  put(s.at('repo', 'Cargo.toml'), 1);
  const folder = (...parts) => {
    const debug = buildFolder(s.at('repo', ...parts));
    unit(debug, { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
    put(s.at('repo', ...parts, 'doc', 'index.html'), 30);
    return s.at('repo', ...parts);
  };
  const [primary, idle, lane, tracked, manifest, fresh, read] = [['target'], ['target-old'], ['target-lanes', 'one'], ['target-tracked'], ['target-manifest'], ['target-fresh'], ['target-read']].map((p) => folder(...p));
  put(join(manifest, 'Cargo.toml'), 30);
  put(join(fresh, 'doc', 'a', 'b', 'new.html'), 1);
  aged(join(read, 'debug', '.fingerprint', `x-${H.a}`, 'lib-x'), 30, 1);
  execFileSync('git', ['init', '-q'], { cwd: s.at('repo') });
  execFileSync('git', ['add', '-f', 'target-tracked/CACHEDIR.TAG'], { cwd: s.at('repo') });
  const byHand = [
    ['shots', 'a.png'], ['tmp', 'notes.txt'], ['old-copy.exe'], ['debug', 'close-probe-1.exe'], ['debug', 'my-shots', 'a.png'], ['debug', 'deps', 'editor.exe'], ['debug', 'incremental', 'notes', 'a.txt'],
    ['debug', 'examples', `hand-${H.d}.exe`], ['wasm32-unknown-unknown', 'notes.txt'],
  ].map((parts, i) => {
    const dir = folder(`target-hand${i}`);
    if (parts[0].startsWith('wasm32')) unit(join(dir, parts[0], 'debug'), { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
    put(join(dir, ...parts), 30);
    return join(dir, ...parts);
  });
  linkSync(join(idle, 'debug', 'deps', `libx-${H.a}.rlib`), join(idle, 'debug', 'libx.rlib'));
  put(join(idle, 'debug', 'libx.d'), 30);
  const settle = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory()) settle(join(dir, e.name));
      if (!['lib-x', 'new.html'].includes(e.name)) aged(join(dir, e.name), 30);
    }
    aged(dir, 30);
  };
  findBuildDirs(s.at('repo')).forEach((b) => settle(b.dir));
  const planned = await sweep({ roots: [s.root], cfg: ROOMY, holds: [], dryRun: true, system: QUIET });
  ok('the preview of a whole folder lists what lies in it', planned.drives[0].items.some((it) => it.kind === 'folder' && it.paths.some((p) => p.endsWith('target-old/doc'))));
  const receipt = await sweep({ roots: [s.root], cfg: ROOMY, holds: [], system: QUIET });
  same('an idle folder holding anything cargo did not provably make never goes whole', byHand.filter((p) => !existsSync(p)), []);
  ok('the idle folder and the idle lane go whole', receipt.wholeDirs === 2 && !existsSync(idle) && !existsSync(lane));
  ok('a primary target stays whole inside the limits', existsSync(join(primary, 'doc', 'index.html')) && existsSync(join(primary, 'debug', 'deps', `libx-${H.a}.rlib`)));
  ok('a tracked folder, one holding a manifest and one with a fresh file deep inside stay', [tracked, manifest, fresh].every((d) => existsSync(join(d, 'doc', 'index.html'))));
  ok('a folder whose units a build read yesterday stays whole', existsSync(join(read, 'debug', 'deps', `libx-${H.a}.rlib`)));
  s.remove();
}

// 8. sizes count what deleting frees: a file with a link outside the item frees nothing
{
  const s = scratch('sweep-links');
  const debug = buildFolder(s.at('target'));
  unit(debug, { pkg: 'app', unit: 'bin-app', hash: H.a, ageDays: 3, bytes: 1000, files: [`app-${H.a}.exe`, `app-${H.a}.pdb`] });
  linkSync(join(debug, 'deps', `app-${H.a}.exe`), join(debug, 'app.exe'));
  const { items, total } = inventory(debug, { accessTimes: true });
  same('a program linked into the profile folder counts once in the total and nothing in what is freed', [items[0].bytes, total], [1000, 2000]);
  s.remove();
}

// 9. the last line of defence: an item that names anything but a hash-named cargo entry is refused before it deletes
{
  const s = scratch('sweep-refuse');
  const debug = buildFolder(s.at('target'));
  put(join(debug, 'game.exe'), 1);
  put(join(debug, 'deps', `libx-${H.a}.rlib`), 1);
  const refused = (path) => { assert.throws(() => removeItem({ kind: 'unit', profile: debug, paths: [join(debug, 'deps', `libx-${H.a}.rlib`), path] }), /refused to delete/); passed += 1; };
  for (const path of [join(debug, 'game.exe'), join(debug, 'deps'), debug, s.at('target'), s.at(`x-${H.a}`), join(debug, 'deps', 'x', `y-${H.a}`), join(debug, 'shots', `y-${H.a}`)]) refused(path);
  ok('nothing was deleted by a refused item', existsSync(join(debug, 'deps', `libx-${H.a}.rlib`)) && existsSync(join(debug, 'game.exe')));
  s.remove();
}

// 10. discovery and the command line
{
  const s = scratch('sweep-cli');
  put(s.at('a', 'rapid-game', 'rust', 'sub', 'Cargo.toml'), 1);
  unit(buildFolder(s.at('a', 'rapid-game', 'rust', 'sub', 'target')), { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
  unit(buildFolder(s.at('b', 'node_modules', 'pkg', 'target')), { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
  unit(buildFolder(s.at('off', 'target')), { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 30 });
  same('a submodule target is found at depth, node_modules and a skipped tree are not', findBuildDirs(s.root, (d) => d === s.at('off')).map((b) => b.dir), [s.at('a', 'rapid-game', 'rust', 'sub', 'target')]);
  const env = { ...process.env, CLAUDE_KIT_REGISTRY: join(s.home, 'registry.json'), CLAUDE_KIT_BUILD_SLOT_DIR: join(s.home, 'slots') };
  writeFileSync(env.CLAUDE_KIT_REGISTRY, JSON.stringify({ projects: { a: s.at('a') }, excluded: [s.at('off')] }));
  // A cap anything is over, with the switch off.
  writeFileSync(join(s.home, 'claude-kit-build-storage.json'), JSON.stringify({ capGb: 1e-9 }));
  const run = (...args) => spawnSync(process.execPath, [SCRIPT, ...args], { encoding: 'utf8', env });
  const before = listing(s.root);
  const list = join(s.home, 'list.tsv');
  const first = run('--daily-suite', '--json');
  const printed = JSON.parse(first.stdout);
  ok('the job as it is installed today deletes nothing while the switch is off', first.status === 0 && printed.dryRun === true && printed.removed === 1);
  same('nothing on disk changed', listing(s.root), before);
  ok('an excluded tree is not measured', printed.buildDirs === 1);
  ok('the run is logged without its paths', readFileSync(join(s.home, 'build-sweep.log'), 'utf8').trim().split('\n').length === 1 && lastReceipt().trigger === 'nightly' && !lastReceipt().drives[0].items);
  const dry = run('--dry-run', '--list', list);
  ok('a dry run prints by drive and project and logs nothing', /nothing deleted/.test(dry.stdout) && /would remove .* 1 compiled units, last used 30d ago/.test(dry.stdout) && readFileSync(join(s.home, 'build-sweep.log'), 'utf8').trim().split('\n').length === 1);
  ok('--list writes every path with its reason', readFileSync(list, 'utf8').includes(`libx-${H.a}.rlib`));
  const status = run('--status');
  ok('--status reads the ledger', /build storage: limits are only reported/.test(status.stdout) && /cap .*\n {2}a 0\.0 GB/.test(status.stdout));
  const logged = readFileSync(join(s.home, 'build-sweep.log'), 'utf8');
  const unknown = run('--dry-rum');
  ok('a flag it does not know is refused before anything runs', unknown.status === 2 && /--dry-rum/.test(unknown.stderr) && unknown.stdout === '');
  const help = run('--help');
  ok('--help prints the usage and runs nothing', help.status === 0 && /usage:/.test(help.stdout) && !/removed|would remove/.test(help.stdout));
  same('neither one logged a run', readFileSync(join(s.home, 'build-sweep.log'), 'utf8'), logged);
  s.remove();
}

{
  // A drive near its cap, still within it, gives up the compile cache no build used for over a day, and nothing else.
  const s = scratch('sweep-stale');
  put(s.at('a', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('a', 'target'));
  const BYTES = 100000;
  unit(debug, { pkg: 'serde', unit: 'lib-serde', hash: H.a, ageDays: 5 });
  session(debug, 'game-1a2b3c4d5e6f7', 5, BYTES);
  session(debug, 'tool-7f6e5d4c3b2a1', 0.5, BYTES);
  const cacheNames = () => readdirSync(join(debug, 'incremental')).sort();
  await sweep({ roots: [s.root], cfg: ROOMY, holds: [], system: QUIET });
  same('with room to spare a day-old cache stays', cacheNames(), ['game-1a2b3c4d5e6f7', 'tool-7f6e5d4c3b2a1']);
  const receipt = await sweep({ roots: [s.root], cfg: limits(2.2 * BYTES), holds: [], system: QUIET });
  same('a filling drive loses it, under its cap',[cacheNames(), receipt.drives[0].rows.map((r) => r.reason)], [['tool-7f6e5d4c3b2a1'], ['stale']]);
  s.remove();
}

console.log(`build-sweep: ${passed} passed, 0 failed`);
