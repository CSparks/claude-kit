// clean-guard.test.mjs — `cargo clean` through the build shim is refused while another live session or writer uses the
// folder (KIT-T2222). The cargo here is a fake that only says it was reached: nothing is ever cleaned.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { gitRootOfFile } from '../../hooks/lib/paths.mjs';
import { HELD_ENV } from './build-env.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const REACHED = 'fake cargo reached';
const ME = 'session-me|agent-me';

// A scratch machine: a checkout, a folder outside it, empty holder and slot registries, and the fake cargo.
function machine(t, { registry = true } = {}) {
  const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'clean-guard-')));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const [checkout, outside, holders, slots, bin] = ['checkout', 'private-target', 'holders', 'slots', 'bin'].map((n) => join(base, n));
  for (const dir of [checkout, outside, slots, bin, ...(registry ? [holders] : [])]) mkdirSync(dir, { recursive: true });
  spawnSync('git', ['init', '-q', checkout]);
  writeFileSync(join(checkout, 'Cargo.toml'), '[workspace]\n');
  const probe = join(bin, 'probe.mjs');
  // `metadata` answers with the folder FAKE_TARGET names, as a workspace's cargo config would, and fails without it.
  writeFileSync(probe, `
if (process.argv[2] !== 'metadata') console.log('${REACHED}');
else if (!process.env.FAKE_TARGET) process.exit(1);
else console.log(JSON.stringify({ packages: [], workspace_members: [], workspace_root: process.cwd(), target_directory: process.env.FAKE_TARGET }));
`);
  const win = process.platform === 'win32';
  const cargo = join(bin, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(cargo, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(cargo, 0o755);

  const env = {
    ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, CLAUDE_KIT_HOLDERS_DIR: holders, CLAUDE_KIT_BUILD_SLOT_DIR: slots,
    CLAUDE_KIT_BUG_STORE: join(base, 'no-kit-store'), CLAUDE_KIT_REAP_STAMP_DIR: join(base, 'state'), [WRITER_ENV]: ME,
  };
  delete env[HELD_ENV];
  delete env.CARGO_TARGET_DIR;

  const record = (code) => {
    const lib = new URL('../../hooks/lib/checkout-holder.mjs', import.meta.url).href;
    const r = spawnSync(process.execPath, ['--input-type=module', '-e', `import * as h from '${lib}'; ${code}`], { env, encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
  };
  const tree = (dir) => JSON.stringify(gitRootOfFile(join(dir, 'Cargo.toml')));
  return {
    base, checkout, outside, env,
    holder: (session, dir = checkout) => record(`h.beatHolder({ tree: ${tree(dir)}, session: '${session}', label: 'main thread' });`),
    claim: (session, agent) => record(`h.claimFile({ tree: ${tree(checkout)}, session: '${session}', agent: '${agent}', rel: 'src/lib.rs' });`),
    build: (rec) => writeFileSync(join(slots, `${SLOT_PREFIX}other`), JSON.stringify({ pid: process.pid, host: hostname(), jobs: 1, label: 'cargo test -p x', ts: new Date().toISOString(), ...rec })),
    cargo: (args, extra = {}) => spawnSync(process.execPath, [RUNNER, 'cargo', ...args], { env: { ...env, ...extra }, cwd: checkout, encoding: 'utf8' }),
  };
}

const passed = (r) => { assert.equal(r.status, 0, r.stderr); assert.match(r.stdout, new RegExp(REACHED)); };
const refused = (r, who) => {
  assert.equal(r.status, 64, r.stderr || r.stdout);
  assert.doesNotMatch(r.stdout, new RegExp(REACHED), 'cargo never started');
  assert.match(r.stderr, who);
  assert.match(r.stderr, /private CARGO_TARGET_DIR/);
  assert.match(r.stderr, /NOT CLEANED/);
};

test('with nobody else live, a clean runs', (t) => {
  const m = machine(t);
  m.holder('session-me');
  m.claim('session-me', 'agent-me');
  m.build({ writer: ME, cwd: m.checkout });
  passed(m.cargo(['clean', '-p', 'x']));
});

test('another live session refuses every form of clean and is named', (t) => {
  const m = machine(t);
  m.holder('session-other');
  for (const args of [['clean'], ['clean', '-p', 'x'], ['clean', '--release'], ['+nightly', 'clean'], ['clean', '--target-dir', 'target'], ['-q', 'clean']]) {
    refused(m.cargo(args), /main thread of session session-other/);
  }
  passed(m.cargo(['clean', '--dry-run']));
});

test('another agent of the same session refuses it and is named', (t) => {
  const m = machine(t);
  m.claim('session-me', 'agent-peer');
  refused(m.cargo(['clean']), /agent agent-peer of session session-me/);
});

test('a test run another writer holds cores for refuses it, though that writer edited nothing', (t) => {
  const m = machine(t);
  m.build({ writer: 'session-other|', cwd: m.checkout });
  refused(m.cargo(['clean', '-p', 'x']), /session-other, running pid \d+ "cargo test -p x"/);
});

test('a target folder outside the checkout is cleaned unless a running build records it', (t) => {
  const m = machine(t);
  m.holder('session-other');
  passed(m.cargo(['clean', '--target-dir', m.outside]));
  passed(m.cargo(['clean'], { CARGO_TARGET_DIR: m.outside }));
  m.build({ writer: 'session-other|', cwd: m.base, targetDir: m.outside });
  refused(m.cargo(['clean'], { CARGO_TARGET_DIR: m.outside }), /session-other, running pid/);
});

test('a known target folder inside the checkout: a build elsewhere with its own folder is no user of it', (t) => {
  const m = machine(t);
  m.build({ writer: 'session-other|', cwd: m.base, targetDir: m.outside });
  m.build({ writer: 'session-other|', cwd: m.base });
  passed(m.cargo(['clean'], { FAKE_TARGET: join(m.checkout, 'target') }));
});

test('a target folder cargo config puts outside the checkout is guarded by the checkout\'s writers and by builds on it', (t) => {
  const m = machine(t);
  const configured = { FAKE_TARGET: m.outside };
  m.holder('session-other');
  refused(m.cargo(['clean'], configured), /session-other, writing in/);
  const alone = machine(t);
  alone.build({ writer: 'session-other|', cwd: alone.base, targetDir: alone.outside });
  refused(alone.cargo(['clean'], { FAKE_TARGET: alone.outside }), /session-other, running pid/);
});

test('a writer in a submodule of the checkout refuses the clean of the workspace', (t) => {
  const m = machine(t);
  const sub = join(m.checkout, 'framework');
  spawnSync('git', ['init', '-q', sub]);
  writeFileSync(join(sub, 'Cargo.toml'), '[package]\n');
  writeFileSync(join(m.checkout, '.gitmodules'), '[submodule "framework"]\n\tpath = framework\n');
  m.holder('session-other', sub);
  refused(m.cargo(['clean']), /session-other/);
});

test('a running builds --run of another writer refuses it; an ended one and one past twice its limit do not', (t) => {
  const m = machine(t);
  const runs = join(m.checkout, 'target', 'broker', 'runs');
  mkdirSync(runs, { recursive: true });
  const limitS = 600;
  const run = (id, status, ageS) => writeFileSync(join(runs, `${id}.json`), JSON.stringify({ id, status, writer: 'session-other|', command: 'probe.exe', limitS, startedAt: new Date(Date.now() - ageS * 1000).toISOString() }));
  run('run-ended', 'ended', 1);
  run('run-stale', 'running', 2 * limitS + 1);
  passed(m.cargo(['clean']));
  run('run-live', 'running', 1);
  refused(m.cargo(['clean']), /session-other, with run run-live in progress: probe\.exe/);
});

test('records that cannot be read refuse the clean and say so', (t) => {
  refused(machine(t, { registry: false }).cargo(['clean']), /Cannot tell whether another session is using this folder/);
});

test('a session that cannot be identified is refused by any live writer, and passes when there is none', (t) => {
  const m = machine(t);
  const anonymous = { [WRITER_ENV]: '', CLAUDE_CODE_SESSION_ID: '' };
  passed(m.cargo(['clean'], anonymous));
  m.holder('session-other');
  refused(m.cargo(['clean'], anonymous), /session-other/);
});
