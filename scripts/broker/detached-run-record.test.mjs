// detached-run-record.test.mjs — the run record of `builds --run` is never read half-written (KIT-T2092) and a running record
// carries its queue wait, so `builds --result` shows the running time against the limit apart from the wait (KIT-T2090).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describeRun, launchOutcome, readRun, startRun, waitRun, writeRecord } from './detached-run.mjs';
import { buildQueued } from './queued-wait-harness.mjs';

const STATUS_CLI = fileURLToPath(new URL('./build-status.mjs', import.meta.url));
const QUEUE_MODULE = fileURLToPath(new URL('./queue-timeout.mjs', import.meta.url)).replace(/\\/g, '/');
const runsDir = (root) => join(root, 'target', 'broker', 'runs');

function checkout() {
  const root = mkdtempSync(join(tmpdir(), 'drr-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  return root;
}
const script = (root, body) => {
  const file = join(root, `s${Math.random().toString(36).slice(2, 6)}.mjs`);
  writeFileSync(file, body);
  return `node "${file.replace(/\\/g, '/')}"`;
};
const ended = (id) => ({ id, command: 'x', cwd: '.', root: '.', out: 'o.txt', status: 'ended', exit: 0, startedAt: '2026-12-18T00:00:00.000Z', endedAt: '2026-12-18T00:00:01.000Z' });

test('KIT-T2092: waitRun keeps polling while the record file cannot be parsed, and returns the record once it can', () => {
  const root = checkout();
  mkdirSync(runsDir(root), { recursive: true });
  const file = join(runsDir(root), 'run-torn.json');
  writeFileSync(file, '{"id":"run-torn","comm');
  assert.equal(readRun(root, 'run-torn'), null);
  let slept = 0;
  const sleep = () => { if (++slept === 2) writeFileSync(file, JSON.stringify(ended('run-torn'))); };
  const record = waitRun(root, 'run-torn', { capS: 30, pollMs: 1, sleep });
  assert.equal(record?.status, 'ended');
  assert.equal(slept, 2);
});

test('KIT-T2092: waitRun answers null at once for a record that does not exist', () => {
  const root = checkout();
  assert.equal(waitRun(root, 'run-nothing', { capS: 30, pollMs: 1, sleep: () => assert.fail('no polling for an absent record') }), null);
});

test('KIT-T2092: a record that stays unreadable ends at the cap with null, never a throw', () => {
  const root = checkout();
  mkdirSync(runsDir(root), { recursive: true });
  writeFileSync(join(runsDir(root), 'run-bad.json'), '{');
  let clock = 0;
  assert.equal(waitRun(root, 'run-bad', { capS: 2, pollMs: 1, now: () => clock, sleep: () => { clock += 1000; } }), null);
});

test('KIT-T2092: writeRecord replaces the record whole and leaves no staging file', () => {
  const root = checkout();
  mkdirSync(runsDir(root), { recursive: true });
  const file = join(runsDir(root), 'run-a.json');
  writeRecord(file, { id: 'run-a', status: 'running' });
  writeRecord(file, ended('run-a'));
  assert.equal(JSON.parse(readFileSync(file, 'utf8')).status, 'ended');
  assert.deepEqual(readdirSync(runsDir(root)), ['run-a.json']);
});

test('KIT-T2092: a launch whose record cannot be read is reported plainly, naming the run and how to read it later', () => {
  const outcome = launchOutcome(null, { id: 'run-1', root: 'D:/x' });
  assert.match(outcome.text, /could not be read after the launch/);
  assert.match(outcome.text, /run-1/);
  assert.match(outcome.text, /builds --result run-1/);
  assert.equal(outcome.exit, 2);
  assert.equal(launchOutcome(ended('run-2'), { id: 'run-2', root: '.' }).exit, 0);
});

test('KIT-T2092: a builds --run whose command holds a grep -E -A3 filter ends with the command output and its exit, no crash', () => {
  const root = checkout();
  const inner = script(root, "console.log('warning: unused x'); console.log('detail 1'); console.log('detail 2'); console.log('other');");
  const filtered = `${inner} 2>&1 | grep -E -A3 '^(warning|error)' | tail -5`;
  const run = spawnSync(process.execPath, [STATUS_CLI, '--run', filtered, '--timeout', '30', '--tool-timeout', '60'], { cwd: root, encoding: 'utf8' });
  assert.equal(run.status, 0, `${run.stdout}\n${run.stderr}`);
  assert.match(run.stdout, /warning: unused x/);
  assert.match(run.stdout, /detail 2/);
  assert.doesNotMatch(`${run.stdout}${run.stderr}`, /no such run record|TypeError/);
});

test('KIT-T2090: a running record carries the queue wait so far, and builds --result shows it apart from the running time', async () => {
  const root = checkout();
  const body = `import { markWaiting } from 'file:///${QUEUE_MODULE}'; markWaiting(); await new Promise((r) => setTimeout(r, 6000));`;
  const record = startRun({ command: script(root, body), cwd: root, root, limitS: 600 });
  await buildQueued(record, 30);
  const early = waitRun(root, record.id, { capS: 3 });
  assert.equal(early.status, 'running');
  assert.ok(readRun(root, record.id).waitedS >= 1, `the record holds the wait so far (${readRun(root, record.id).waitedS})`);
  const text = describeRun(readRun(root, record.id));
  assert.match(text, /queued \d+ s, not counted in the limit/);
  assert.match(text, /ran \d+ s/);
  assert.ok(existsSync(record.out));
});
