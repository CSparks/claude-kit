// link-recover.test.mjs — a stale-incremental link failure clears that crate's incremental units and retries once.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { linkFailure, recoverLink, targetDirOf } from './link-recover.mjs';
import { LINKING_CRATE, staleLinkLog } from './link-recover-fixture.mjs';
import { runCancellable } from './run-cancellable.mjs';

const LOG = 'error: linking with `rust-lld.exe` failed: exit code: 1\n  = note: rust-lld: error: undefined symbol: anon.2c8028dcd674d3391505e3ac3e7b112a.6.llvm.11184885677625199351\nerror: could not compile `dirt-empire` (test "x") due to 1 previous error\n';

test('detects the link failure and names the crate; ordinary failures are not link failures', () => {
  assert.deepEqual(linkFailure(LOG), { crate: 'dirt-empire' });
  assert.equal(linkFailure('error[E0308]: mismatched types\nerror: could not compile `dirt-empire`'), null);
  assert.equal(linkFailure('error: linking with `cc` failed\nundefined reference to `foo`'), null);
});

test('a link-failing command clears only that crate\'s incremental units, retries once, logs it', () => {
  const root = mkdtempSync(join(tmpdir(), 'linkrec-'));
  const inc = join(root, 'target', 'debug', 'incremental');
  for (const d of ['dirt_empire-aaa', 'other-bbb']) { mkdirSync(join(inc, d), { recursive: true }); writeFileSync(join(inc, d, 'f'), 'x'); }
  const script = join(root, 'run.cjs');
  const counter = join(root, 'count');
  writeFileSync(script, `const fs=require('fs');const n=fs.existsSync(${JSON.stringify(counter)})?1:0;fs.writeFileSync(${JSON.stringify(counter)},'1');if(n===0){console.log(${JSON.stringify(LOG)});process.exit(1)}`);
  const logPath = join(root, 'out.log');
  const r = runCancellable(`node ${script}`, { cwd: root, targetDir: join(root, 'target'), logPath, jobs: 1 }, { shouldCancel: () => false, pollMs: 20 });
  assert.equal(r.exit, 0);
  assert.match(r.recovered, /cleared 1 incremental unit\(s\) of dirt-empire/);
  assert.ok(!existsSync(join(inc, 'dirt_empire-aaa')));
  assert.ok(existsSync(join(inc, 'other-bbb')), 'negative control: other crates untouched');
  assert.match(readFileSync(logPath, 'utf8'), /\[broker\] link failure.*retry exit 0/);
});

test('road-generator zz_probe_halls log: the stale crate is the one whose rlib the undefined symbols are referenced from, not the crate that was linking', () => {
  const failure = linkFailure(staleLinkLog('/tmp/rdg/target'));
  assert.equal(failure.crate, LINKING_CRATE);
  assert.deepEqual(failure.from, ['rg_floorplan']);
  assert.equal(linkFailure(LOG).from, undefined, 'a log with no rlib frames names no referencing crate');
});

test('recovering that log clears rg-floorplan\'s incremental units, which the linking crate\'s name alone never reached', () => {
  const target = mkdtempSync(join(tmpdir(), 'linkrec-'));
  const inc = join(target, 'debug', 'incremental');
  for (const d of ['rg_floorplan-aaa', 'rg_floorplan-bbb', 'zz_probe_halls-ccc', 'rg_roads-ddd']) { mkdirSync(join(inc, d), { recursive: true }); writeFileSync(join(inc, d, 'f'), 'x'); }
  const note = recoverLink(target, linkFailure(staleLinkLog(target)));
  assert.ok(!existsSync(join(inc, 'rg_floorplan-aaa')) && !existsSync(join(inc, 'rg_floorplan-bbb')));
  assert.ok(existsSync(join(inc, 'rg_roads-ddd')), 'negative control: an unrelated crate stays');
  assert.match(note, /cleared 2 incremental unit\(s\) of rg_floorplan, rg-buildings and retried once/);
});

const real = (p) => realpathSync.native(p);
const checkout = () => { const root = mkdtempSync(join(tmpdir(), 'linkrec-')); mkdirSync(join(root, 'target')); return root; };

test('the target folder is read from the linker\'s /OUT: path in the log when it lies inside the checkout', () => {
  const root = checkout();
  const target = join(root, 'rust', 'target');
  mkdirSync(target, { recursive: true });
  assert.equal(targetDirOf(staleLinkLog(target), { cwd: root, root, env: {} }), real(target));
  mkdirSync(join(root, 'envtarget'));
  assert.equal(targetDirOf('no linker path here', { cwd: root, root, env: { CARGO_TARGET_DIR: join(root, 'envtarget') } }), real(join(root, 'envtarget')));
  assert.equal(targetDirOf('no linker path here', { cwd: root, root, env: {} }), real(join(root, 'target')));
  assert.equal(targetDirOf('no linker path here', { cwd: tmpdir(), root: tmpdir(), env: {} }), null);
});

test('a UNC or device path in the log is never used or touched; the configured target or <cwd>/target stands in', () => {
  const root = checkout();
  for (const unc of ['\\\\evil-host\\share\\target', '//evil-host/share/target', '\\\\.\\C:\\target', '\\\\?\\C:\\target']) {
    assert.equal(targetDirOf(staleLinkLog(unc), { cwd: root, root, env: {} }), real(join(root, 'target')), unc);
    assert.equal(targetDirOf(staleLinkLog(unc), { cwd: tmpdir(), root: tmpdir(), env: {} }), null, `${unc}: no fallback, no recovery`);
  }
});

// The log's path is judged by its text first: a rejected path reaches no filesystem function. `realpath` is a recording stand-in.
const WIN = { platform: 'win32', root: 'D:\\dev\\road-generator\\rapid-game', cwd: 'D:\\dev\\road-generator\\rapid-game\\rust', env: {} };
const FALLBACK = 'D:\\dev\\road-generator\\rapid-game\\rust\\target';
function judged(logPath, opts = WIN) {
  const calls = [];
  const realpath = (p) => { calls.push(p); return p; };
  return { target: targetDirOf(staleLinkLog(logPath), { ...opts, realpath }), calls };
}

test('a log path is accepted by text only as a drive-absolute path inside the checkout or equal to the configured target', () => {
  const real = 'D:\\dev\\road-generator\\rapid-game\\rust\\target';
  assert.equal(judged(real).target, real, 'the road-generator log case');
  assert.equal(judged('d:\\DEV\\Road-Generator\\RAPID-game\\rust\\target').target, 'd:\\DEV\\Road-Generator\\RAPID-game\\rust\\target', 'case is ignored on Windows');
  assert.equal(judged('E:\\shared\\target', { ...WIN, env: { CARGO_TARGET_DIR: 'E:\\shared\\target' } }).target, 'E:\\shared\\target', 'the configured target outside the checkout');
  assert.equal(judged('/work/repo/rust/target', { platform: 'linux', root: '/work/repo', cwd: '/work/repo/rust', env: {} }).target, '/work/repo/rust/target');
});

test('a rejected log path is replaced by the fallback and no filesystem function is called with it', () => {
  const rejected = [
    ['\\??\\UNC\\host\\share\\target', 'host'],
    ['\\\\?\\UNC\\host\\share\\target', 'host'],
    ['\\\\host\\share\\target', 'host'],
    ['//host/share/target', 'host'],
    ['\\\\?\\D:\\dev\\road-generator\\rapid-game\\rust\\target', '?'],
    ['\\\\.\\D:\\dev\\road-generator\\rapid-game\\target', '.\\d:'],
    ['C:foo\\target', 'c:foo'],
    ['D:\\dev\\road-generator\\rapid-game-evil\\target', 'rapid-game-evil'],
    ['D:\\dev\\road-generator-evil\\target', 'road-generator-evil'],
    ['D:\\dev\\road-generator\\rapid-game\\..\\..\\other\\target', 'other'],
    ['D:\\dev\\road-generator\\rapid-game\\rust\\target:stream', 'stream'],
  ];
  for (const [path, marker] of rejected) {
    const { target, calls } = judged(path);
    assert.equal(target, FALLBACK, path);
    assert.ok(calls.every((c) => !c.toLowerCase().includes(marker)), `${path}: realpath saw ${JSON.stringify(calls)}`);
  }
  const posix = judged('//host/share/target', { platform: 'linux', root: '/work/repo', cwd: '/work/repo/rust', env: {} });
  assert.equal(posix.target, '/work/repo/rust/target');
  assert.ok(posix.calls.every((c) => !c.includes('host')));
});

test('a path outside the checkout is ignored, unless it is the configured CARGO_TARGET_DIR', () => {
  const root = checkout();
  const outside = mkdtempSync(join(tmpdir(), 'linkrec-outside-'));
  assert.equal(targetDirOf(staleLinkLog(outside), { cwd: root, root, env: {} }), real(join(root, 'target')));
  assert.equal(targetDirOf(staleLinkLog(outside), { cwd: root, root, env: { CARGO_TARGET_DIR: outside } }), real(outside));
});

test('a link inside the checkout that leads out of it is followed and refused', () => {
  const root = checkout();
  const outside = mkdtempSync(join(tmpdir(), 'linkrec-outside-'));
  symlinkSync(outside, join(root, 'escape'), 'junction');
  assert.equal(targetDirOf(staleLinkLog(join(root, 'escape')), { cwd: root, root, env: {} }), real(join(root, 'target')));
  symlinkSync(outside, join(root, 'linked'), 'junction');
  rmSync(join(root, 'target'), { recursive: true });
  symlinkSync(outside, join(root, 'target'), 'junction');
  assert.equal(targetDirOf('no linker path here', { cwd: root, root, env: {} }), null, 'a <cwd>/target that leads out is refused too');
});

test('a crate name that is not plain crate-name characters is never used: the failure is not recovered', () => {
  const frame = (name) => `error: linking with \`cc\` failed\n= note: undefined symbol: anon.ab12.1.llvm.2\n>>> lib${name}-0123456789abcdef.rlib(x.o)\nerror: could not compile \`rg-ok\` (lib)\n`;
  const named = (name) => `error: linking with \`cc\` failed\n= note: undefined symbol: anon.ab12.1.llvm.2\nerror: could not compile \`${name}\` (test "x")\n`;
  for (const bad of ['..\\..\\evil', '../../evil', 'a/b', 'a\\b', 'a b']) assert.equal(linkFailure(named(bad)), null, JSON.stringify(bad));
  assert.deepEqual(linkFailure(frame('..\\x')).from, undefined, 'a frame whose crate holds a separator names no crate');
  assert.deepEqual(linkFailure(named('rg-ok_2')), { crate: 'rg-ok_2' });
});

test('a plain failure is not retried', () => {
  const root = mkdtempSync(join(tmpdir(), 'linkrec-'));
  const r = runCancellable('node -e "process.exit(3)"', { cwd: root, targetDir: root, logPath: join(root, 'o.log'), jobs: 1 }, { shouldCancel: () => false, pollMs: 20 });
  assert.equal(r.exit, 3);
  assert.equal(r.recovered, undefined);
});
