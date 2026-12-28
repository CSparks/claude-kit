// build-run-priority.test.mjs — the whole build tree starts at lowered CPU priority, and a program `cargo run` starts
// keeps the priority the build was called with (KIT-T2214). The fake cargo stands for the rustup proxy: it starts a
// further process at once, and on Windows starts a built program through the configured runner.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { constants, getPriority, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { HELD_ENV } from './build-env.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const WIN = process.platform === 'win32';
const { PRIORITY_NORMAL, PRIORITY_BELOW_NORMAL, PRIORITY_LOW } = constants.priority;
// Long enough for the tool to start its own child before build-run's next statement after spawn runs.
const SPAWN_STALL_MS = 1500;

const REPORT = 'import { getPriority } from "node:os"; console.log(JSON.stringify({ priority: getPriority(), flags: Object.keys(process.env).filter((k) => /RUN_PRIORITY/.test(k)) }));';

const TOOL = `
import { spawnSync } from 'node:child_process';
const [report, exe, ...args] = process.argv.slice(2);
const seen = (file, argv) => JSON.parse(spawnSync(file, argv, { encoding: 'utf8' }).stdout);
const child = seen(process.execPath, [report]);
const config = args[args.indexOf('--config') + 1] || '';
const runner = config.match(/runner=\\['([^']+)','([^']+)'\\]/);
const program = runner ? seen(runner[1], [runner[2], exe, report]) : seen(exe, [report]);
console.log(JSON.stringify({ child, program }));
`;

const STALL = `
import cp from 'node:child_process';
import { syncBuiltinESMExports } from 'node:module';
const spawn = cp.spawn;
cp.spawn = (...a) => { const c = spawn(...a); Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ${SPAWN_STALL_MS}); return c; };
syncBuiltinESMExports();
`;

function fixture(dir) {
  const [tool, report, stall] = ['tool.mjs', 'report.mjs', 'stall.mjs'].map((n) => join(dir, n));
  const exe = join(dir, WIN ? 'program.exe' : 'program');
  writeFileSync(tool, TOOL);
  writeFileSync(report, REPORT);
  writeFileSync(stall, STALL);
  copyFileSync(process.execPath, exe);
  const cargo = join(dir, WIN ? 'cargo.cmd' : 'cargo');
  writeFileSync(cargo, WIN ? `@"${process.execPath}" "${tool}" "${report}" "${exe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${tool}" "${report}" "${exe}" "$@"\n`);
  if (!WIN) { chmodSync(cargo, 0o755); chmodSync(exe, 0o755); }
  return stall;
}

function build(args, { game = false, ownRunner = false } = {}) {
  assert.equal(getPriority(), PRIORITY_NORMAL, 'the readings below mean nothing unless the test itself runs at normal priority');
  const dir = mkdtempSync(join(tmpdir(), 'build-priority-'));
  try {
    const stall = fixture(dir);
    if (ownRunner) {
      mkdirSync(join(dir, '.cargo'));
      writeFileSync(join(dir, '.cargo', 'config.toml'), "[target.x86_64-pc-windows-msvc]\nrunner = 'my-runner'\n");
    }
    const env = {
      ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(dir, 'no-kit-store'),
      CLAUDE_KIT_BUILD_SLOT_DIR: join(dir, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(dir, 'budget.json'),
      CLAUDE_KIT_PHYSICAL_CORES: '16', CLAUDE_KIT_GAME_RUNNING: game ? '1' : '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5',
      CLAUDE_KIT_COMMIT_FREE_BYTES: String(2 ** 40), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'state'),
    };
    delete env[HELD_ENV];
    const r = spawnSync(process.execPath, ['--import', pathToFileURL(stall).href, RUNNER, 'cargo', ...args], { env, cwd: dir, encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
    return JSON.parse(r.stdout.trim().split('\n').at(-1));
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

test('a process the tool starts at once is already below normal', () => {
  assert.equal(build(['build']).child.priority, PRIORITY_BELOW_NORMAL);
});

test('while a game runs that process is at low priority', () => {
  assert.equal(build(['build'], { game: true }).child.priority, PRIORITY_LOW);
});

test('a test program runs at the lowered priority', () => {
  assert.equal(build(['test']).program.priority, PRIORITY_BELOW_NORMAL);
});

test('a program cargo run starts keeps the priority the build was called with, its compile lowered', () => {
  for (const game of [false, true]) {
    const seen = build(['run'], { game });
    const lowered = game ? PRIORITY_LOW : PRIORITY_BELOW_NORMAL;
    // POSIX cannot raise a niced process, and the program there already took cargo's level.
    assert.equal(seen.program.priority, WIN ? PRIORITY_NORMAL : lowered);
    assert.equal(seen.child.priority, lowered);
    assert.deepEqual(seen.program.flags, [], 'the hand-down variable does not reach the program');
  }
});

test('on Windows a run under the project\'s own runner is not lowered ahead of its program', { skip: !WIN }, () => {
  assert.equal(build(['run'], { ownRunner: true }).program.priority, PRIORITY_NORMAL);
});
