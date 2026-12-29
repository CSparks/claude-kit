// detached-cancel.mjs — `builds --cancel <run id>` ends a queued or running run of the caller's own session (KIT-T2529).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describeRun, readRun, startRun, waitRun } from './detached-run.mjs';
import { buildFolders, queueFor } from './build-folder-queue.mjs';
import { shimmedCommand } from '../../hooks/lib/build-wrap.mjs';

const STATUS_CLI = fileURLToPath(new URL('./build-status.mjs', import.meta.url));
// The folder queue of these runs is this file's own, never the machine's.
process.env.CLAUDE_KIT_BUILD_SLOT_DIR = mkdtempSync(join(tmpdir(), 'dc-slots-'));

function checkout() {
  const root = mkdtempSync(join(tmpdir(), 'dc-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  return root;
}

// A program that says its pid and then runs far longer than any test.
function sleeper(root) {
  const file = join(root, 'sleeper.mjs');
  const pidFile = join(root, 'pid').replace(/\\/g, '/');
  writeFileSync(file, `import { writeFileSync } from 'node:fs'; writeFileSync('${pidFile}', String(process.pid)); setTimeout(() => {}, 90000);`);
  return { command: `node "${file.replace(/\\/g, '/')}"`, pidFile };
}

const isAlive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
const until = (what, check) => {
  for (const begun = Date.now(); !check(); Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50)) assert.ok(Date.now() - begun < 20000, what);
};
const cancel = (root, id, writer) => spawnSync(process.execPath, [STATUS_CLI, '--cancel', id], { cwd: root, encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_BUILD_WRITER: writer } });

test('KIT-T2529: a run of the same session is ended with its programs; another session is refused', () => {
  const root = checkout();
  const { command, pidFile } = sleeper(root);
  const { id } = startRun({ command, cwd: root, root, writer: 'S1|agentX' });
  until('the program starts', () => existsSync(pidFile));
  const pid = Number(readFileSync(pidFile, 'utf8'));

  const refused = cancel(root, id, 'S2|agentX');
  assert.notEqual(refused.status, 0);
  assert.match(refused.stderr, /another session/);
  assert.equal(readRun(root, id).status, 'running');
  assert.ok(isAlive(pid), 'the refused call stops nothing');

  const done = cancel(root, id, 'S1|otherAgent');
  assert.equal(done.status, 0, done.stderr);
  assert.match(done.stdout, /cancelled/);
  const ended = readRun(root, id);
  assert.equal(ended.status, 'cancelled');
  assert.notEqual(ended.exit, 0);
  until('the program ends', () => !isAlive(pid));
  assert.match(describeRun(ended), /cancelled by S1\|otherAgent/);
  assert.match(readFileSync(join(root, 'target', 'broker', 'finished.log'), 'utf8'), new RegExp(`${id} cancelled agent=agentX`));
});

test('KIT-T2529: a cancel call is given its writer, as a run call is', () => {
  const shimmed = shimmedCommand('builds --cancel run-1', 'Bash', 'D:/shims', 'S1|agentX', tmpdir());
  assert.equal(shimmed, "export CLAUDE_KIT_BUILD_WRITER='S1|agentX'; builds --cancel run-1");
});

test('KIT-T2529: a run still waiting for its build folder is ended and never starts', () => {
  const root = checkout();
  const marker = join(root, 'ran').replace(/\\/g, '/');
  const built = join(root, 'out').replace(/\\/g, '/');
  const command = `echo started > "${marker}" && cmake --build "${built}"`;
  const holder = queueFor(buildFolders(command, root), { run: 'holder', command: 'cmake' });
  assert.equal(holder.take(), null);
  try {
    const { id } = startRun({ command, cwd: root, root, writer: 'S1|agentX' });
    until('it waits', () => readRun(root, id).waitingFor);
    const done = cancel(root, id, 'S1|agentX');
    assert.equal(done.status, 0, done.stderr);
    assert.equal(waitRun(root, id, { capS: 10 }).status, 'cancelled');
    assert.equal(existsSync(marker), false);
  } finally {
    holder.release();
  }
});

test('KIT-T2529: a run that already ended, an unknown id and a run with no writer are refused', () => {
  const root = checkout();
  const { id } = startRun({ command: 'exit 0', cwd: root, root, writer: 'S1|agentX' });
  assert.equal(waitRun(root, id, { capS: 20 }).status, 'ended');
  assert.match(cancel(root, id, 'S1|agentX').stderr, /already ended/);
  assert.match(cancel(root, 'run-0-none', 'S1|agentX').stderr, /no such run/);
  const { command, pidFile } = sleeper(root);
  const unnamed = startRun({ command, cwd: root, root });
  until('the program starts', () => existsSync(pidFile));
  assert.match(cancel(root, unnamed.id, 'S1|agentX').stderr, /no session/);
  process.kill(Number(readFileSync(pidFile, 'utf8')));
});
