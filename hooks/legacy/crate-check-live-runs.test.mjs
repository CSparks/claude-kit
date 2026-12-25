#!/usr/bin/env node
// crate-check-live-runs.test.mjs — a writer that stops while its own `builds --run` of cargo check/test is still going is not told
// it ran no check (KIT-T2067); a finished green run counts, a red one, another writer's, another crate's and a dead worker's do not.
// Run: node hooks/crate-check-live-runs.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, finish, gitTop } from '../dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'ccl-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'ccl-holders-'));
const { recordToolWrite } = await import('../lib/tool-writes.mjs');
const { readBroken } = await import('../lib/broken-crates.mjs');

const made = mkdtempSync(join(tmpdir(), 'ccl-tree-'));
execFileSync('git', ['init', '-q'], { cwd: made });
const tree = gitTop(made);
mkdirSync(join(tree, '.ai'), { recursive: true });
const makeCrate = (name) => {
  const dir = join(tree, 'crates', name);
  mkdirSync(join(dir, 'src'), { recursive: true });
  writeFileSync(join(dir, 'Cargo.toml'), `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n`);
  writeFileSync(join(dir, 'src', 'lib.rs'), 'pub fn f() {}\n');
  return dir;
};
const crate = makeCrate('a');
makeCrate('b');
const REL = 'crates/a/src/lib.rs';
const LIMIT_S = 1200;
const HOUR_MS = 3600000;

const hook = (payload) => spawnSync(process.execPath, [fileURLToPath(new URL('./crate-check.mjs', import.meta.url))], { cwd: tree, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', cwd: crate, ...payload }) });
const stop = (agent) => hook({ hook_event_name: 'SubagentStop', agent_id: agent });
const failedCheck = (agent) => hook({ hook_event_name: 'PostToolUse', tool_name: 'Bash', agent_id: agent, tool_input: { command: 'cargo check -p a' }, tool_response: { stdout: '', stderr: `error[E0425]: cannot find value \`x\`\n --> ${REL}:1:15\n  |\nerror: could not compile \`a\`` } });

const runsDir = join(tree, 'target', 'broker', 'runs');
mkdirSync(runsDir, { recursive: true });
const iso = (offsetMs) => new Date(Date.now() + offsetMs).toISOString();
let serial = 0;
const startRun = (agent, fields = {}) => {
  const id = `run-20261201000000-l${serial++}`;
  writeFileSync(join(runsDir, `${id}.json`), JSON.stringify({ id, cwd: crate, root: tree, out: join(tree, 'target', `${id}.txt`), writer: `S1|${agent}`, limitS: LIMIT_S, status: 'running', startedAt: iso(-2000), command: 'cargo check -p a --tests && cargo test -p a -- --nocapture', ...fields }));
};
const edit = (agent) => recordToolWrite(tree, REL, `h-${agent}`, Date.now() - 5000, `S1|${agent}`);

edit('agentNone');
expect('control: an edited crate and no run at all is blocked at stop', stop('agentNone').status, 2);

edit('agentLive');
startRun('agentLive');
expect('a live run of cargo check --tests && cargo test over the edited crate lets the writer stop', stop('agentLive').status, 0);

edit('agentGreen');
startRun('agentGreen', { status: 'ended', exit: 0, endedAt: iso(-1000) });
expect('a finished green run of cargo check --tests && cargo test over the edited crate lets the writer stop', stop('agentGreen').status, 0);

edit('agentRed');
startRun('agentRed', { status: 'ended', exit: 101, endedAt: iso(-1000) });
expect('a finished red run credits nothing: the writer is blocked', stop('agentRed').status, 2);

edit('agentTimeout');
startRun('agentTimeout', { status: 'timeout', exit: undefined, endedAt: iso(-1000) });
expect('a run stopped at its time limit credits nothing', stop('agentTimeout').status, 2);

edit('agentOther');
startRun('agentOther', { command: 'cd ../b && cargo check -p b --tests && cargo test -p b' });
expect('a live run over a different crate leaves the edited crate blocked', stop('agentOther').status, 2);

edit('agentDead');
startRun('agentDead', { startedAt: iso(-3 * HOUR_MS) });
expect('a run recorded as running past twice its limit is a dead worker and credits nothing', stop('agentDead').status, 2);

edit('agentEarly');
startRun('agentEarly', { startedAt: iso(-60000) });
expect('a live run that began before the last edit credits nothing', stop('agentEarly').status, 2);

edit('agentSemi');
startRun('agentSemi', { command: 'cargo check -p a --tests; tail -5 x.txt' });
expect('a live run whose cargo check is joined by ; to another command credits nothing', stop('agentSemi').status, 2);

edit('agentNoCargo');
startRun('agentNoCargo', { command: 'node scripts/x.mjs' });
expect('a live run of no cargo compile credits nothing', stop('agentNoCargo').status, 2);

edit('agentMine');
startRun('agentSomeoneElse');
expect('another writer\'s live run credits nothing', stop('agentMine').status, 2);

edit('agentBroken');
failedCheck('agentBroken');
startRun('agentBroken', { startedAt: iso(1000) });
const markerOf = () => readBroken().some((m) => m.crate.replace(/\\/g, '/').toLowerCase() === crate.replace(/\\/g, '/').toLowerCase());
stop('agentBroken');
expect('a live run covers the edit but never clears the crate a failed check marked broken', markerOf() ? 1 : 0, 1);

finish();
