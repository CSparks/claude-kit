// detached-recover.mjs — a `builds --run` command whose log shows a stale-incremental link failure (KIT-T500's recovery, which
// only the daemon's runCancellable had) clears the stale crate's units and runs the command once more, inside the run's own
// time limit, never while another build holds the same target folder, and says so in the output.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { busyHolds, recoverStaleLink } from './detached-recover.mjs';
import { startRun, waitRun } from './detached-run.mjs';
import { staleLinkLog } from './link-recover-fixture.mjs';

const checkoutRoot = () => mkdtempSync(join(tmpdir(), 'dr-co-'));

// A target folder with two crates' incremental units, inside `root` (the run's checkout).
function target(root = checkoutRoot()) {
  const dir = join(root, 'target');
  for (const d of ['rg_floorplan-aaa', 'rg_roads-bbb']) { mkdirSync(join(dir, 'debug', 'incremental', d), { recursive: true }); writeFileSync(join(dir, 'debug', 'incremental', d, 'f'), 'x'); }
  return dir;
}
const unit = (dir, name) => existsSync(join(dir, 'debug', 'incremental', name));
const idle = { sleep: async () => {}, isAborted: () => false };

test('a quiet target: the failing crate\'s units are cleared and a retry is asked for', async () => {
  const dir = target();
  const r = await recoverStaleLink({ log: staleLinkLog(dir), cwd: dir, root: dirname(dir), env: {}, probe: () => [], ...idle });
  assert.equal(r.retry, true);
  assert.match(r.note, /cleared 1 incremental unit\(s\) of rg_floorplan/);
  assert.ok(!unit(dir, 'rg_floorplan-aaa'));
  assert.ok(unit(dir, 'rg_roads-bbb'), 'negative control: another crate stays');
});

test('another build holds the target: it waits for that build to end before clearing anything', async () => {
  const dir = target();
  const answers = [['pid 7 cargo test'], ['pid 7 cargo test'], []];
  let probes = 0;
  const r = await recoverStaleLink({ log: staleLinkLog(dir), cwd: dir, root: dirname(dir), env: {}, probe: () => answers[probes++], waitMs: 10000, pollMs: 1, ...idle });
  assert.equal(r.retry, true);
  assert.equal(probes, 3);
});

test('another build holds the target past the wait: nothing is cleared, no retry, and the note names the holder', async () => {
  const dir = target();
  const r = await recoverStaleLink({ log: staleLinkLog(dir), cwd: dir, root: dirname(dir), env: {}, probe: () => ['pid 7 cargo test'], waitMs: 0, ...idle });
  assert.equal(r.retry, undefined);
  assert.match(r.note, /not cleared.*pid 7 cargo test.*not retried/);
  assert.ok(unit(dir, 'rg_floorplan-aaa'), 'the units stay while a build may be writing them');
});

test('a command that failed for another reason, and a run already stopped, recover nothing', async () => {
  const dir = target();
  assert.equal(await recoverStaleLink({ log: 'error[E0308]: mismatched types', cwd: dir, root: dirname(dir), env: {}, probe: () => [], ...idle }), null);
  assert.equal(await recoverStaleLink({ log: staleLinkLog(dir), cwd: dir, root: dirname(dir), env: {}, probe: () => ['x'], pollMs: 1, waitMs: 10000, sleep: async () => {}, isAborted: () => true }), null);
  assert.ok(unit(dir, 'rg_floorplan-aaa'));
});

test('a log whose linker path is a UNC share, with no target folder of the run\'s own, clears nothing and does not retry', async () => {
  const root = checkoutRoot();
  const r = await recoverStaleLink({ log: staleLinkLog('\\\\evil-host\\share\\target'), cwd: root, root, env: {}, probe: () => [], ...idle });
  assert.equal(r.retry, undefined);
  assert.match(r.note, /target folder is not known/);
});

test('busyHolds: a live hold whose directory sits in the target\'s checkout is busy; another checkout\'s hold is not', () => {
  const root = mkdtempSync(join(tmpdir(), 'dr-co-'));
  const targetDir = join(root, 'rust', 'target');
  const holds = [
    { pid: 11, cwd: join(root, 'rust', 'world', 'rg-floorplan'), label: 'cargo test -p rg-floorplan' },
    { pid: 12, cwd: root, label: 'cargo check from the demo root' },
    { pid: 13, cwd: mkdtempSync(join(tmpdir(), 'dr-other-')), label: 'cargo build elsewhere' },
  ];
  const busy = busyHolds(targetDir, holds);
  assert.equal(busy.length, 2);
  assert.ok(busy.every((b) => !/elsewhere/.test(b)));
});

test('builds --run: a stale link failure is cleared, the command runs once more, and the output says so; a second failure is final', async () => {
  const root = mkdtempSync(join(tmpdir(), 'dr-run-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  const dir = target(root);
  const slots = mkdtempSync(join(tmpdir(), 'dr-slots-'));
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = slots;
  const counter = join(root, 'count');
  const file = join(root, 'job.mjs');
  writeFileSync(file, `import { appendFileSync } from 'node:fs';\nappendFileSync(${JSON.stringify(counter)}, 'x');\nconsole.log(${JSON.stringify(staleLinkLog(dir))});\nprocess.exit(1);\n`);
  const record = startRun({ command: `node "${file.replace(/\\/g, '/')}"`, cwd: root, root, limitS: 60 });
  const ended = waitRun(root, record.id, { capS: 40 });
  assert.equal(ended.status, 'ended');
  assert.equal(ended.exit, 1);
  assert.equal(readFileSync(counter, 'utf8'), 'xx', 'run once, retried once, never a third time');
  assert.ok(!unit(dir, 'rg_floorplan-aaa'));
  const out = readFileSync(record.out, 'utf8');
  assert.match(out, /\[broker\] link failure.*cleared 1 incremental unit\(s\) of rg_floorplan/);
  assert.match(out, /\[broker\] retry exit 1/);
  assert.equal((out.match(/\[broker\] link failure/g) || []).length, 1);
});

test('builds --run: the retry keeps the run\'s own time limit, it does not get a second one', async () => {
  const root = mkdtempSync(join(tmpdir(), 'dr-run-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  const dir = target(root);
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = mkdtempSync(join(tmpdir(), 'dr-slots-'));
  const counter = join(root, 'count');
  const file = join(root, 'job.mjs');
  writeFileSync(file, `import { existsSync, writeFileSync } from 'node:fs';\nif (existsSync(${JSON.stringify(counter)})) setTimeout(() => {}, 60000);\nelse { writeFileSync(${JSON.stringify(counter)}, '1'); console.log(${JSON.stringify(staleLinkLog(dir))}); process.exit(1); }\n`);
  const record = startRun({ command: `node "${file.replace(/\\/g, '/')}"`, cwd: root, root, limitS: 5 });
  const ended = waitRun(root, record.id, { capS: 40 });
  assert.equal(ended.status, 'timeout');
  assert.ok(Date.parse(ended.endedAt) - Date.parse(ended.startedAt) < 9000, 'one 5 s limit across both runs');
});
