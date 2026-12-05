// detached-run.mjs — the recorded exit is the failing command's own status, never a later pipe stage's (KIT-T1771).
// `cargo build 2>&1 | tail -30` ended the run with tail's exit 0 while cargo had failed.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startRun, waitRun } from './detached-run.mjs';

const WAIT_S = 60;
const FAILING_EXIT = 7;
const FAIL = `node -e "console.log('error: could not compile'); process.exit(${FAILING_EXIT})"`;

function run(command) {
  const root = mkdtempSync(join(tmpdir(), 'drp-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  const record = startRun({ command, cwd: root, root });
  const ended = waitRun(root, record.id, { capS: WAIT_S });
  return { ended, output: readFileSync(ended.out, 'utf8') };
}

test('a failing command piped through tail records its own exit, not tail\'s', () => {
  const { ended, output } = run(`${FAIL} 2>&1 | tail -30`);
  assert.match(output, /could not compile/);
  assert.equal(ended.exit, FAILING_EXIT);
});

test('a failing command piped through a middle stage records its own exit', () => {
  const { ended } = run(`${FAIL} 2>&1 | cat | tail -5`);
  assert.equal(ended.exit, FAILING_EXIT);
});

test('a passing pipeline still records exit 0', () => {
  const { ended, output } = run(`node -e "console.log('built')" 2>&1 | tail -30`);
  assert.match(output, /built/);
  assert.equal(ended.exit, 0);
});
