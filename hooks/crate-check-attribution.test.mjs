#!/usr/bin/env node
// crate-check-attribution.test.mjs — two writers share one crate (KIT-T1727): a broken-crate marker names the writer whose
// edits are in the failing file, says unattributed when several writers hold edits and none is in it, and the stop message
// never presents the checking writer as the breaker.
// Run: node hooks/crate-check-attribution.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, finish, gitTop } from './dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_BUILD_SLOT_DIR = mkdtempSync(join(tmpdir(), 'ca-slots-'));
process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'ca-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'ca-holders-'));
const { readBroken, blockedText, culpritText } = await import('./lib/broken-crates.mjs');
const { recordToolWrite } = await import('./lib/tool-writes.mjs');

const here = (name) => fileURLToPath(new URL(name, import.meta.url));
const FILES = ['x', 'y', 'z'];
const sharedCrate = () => {
  const dir = mkdtempSync(join(tmpdir(), 'ca-tree-'));
  execFileSync('git', ['init', '-q'], { cwd: dir });
  const tree = gitTop(dir);
  mkdirSync(join(tree, '.ai'), { recursive: true });
  const crate = join(tree, 'crates', 'a');
  mkdirSync(join(crate, 'src'), { recursive: true });
  writeFileSync(join(crate, 'Cargo.toml'), '[package]\nname = "a"\nversion = "0.1.0"\nedition = "2021"\n');
  writeFileSync(join(crate, 'src', 'lib.rs'), 'pub fn f() {}\n');
  FILES.forEach((f) => writeFileSync(join(crate, 'src', `${f}.rs`), 'pub fn g() {}\n'));
  return tree;
};
const rel = (f) => `crates/a/src/${f}.rs`;
const failIn = (f) => `error[E0425]: cannot find value \`x\` in this scope\n --> ${rel(f)}:1:15\n  |\nerror: could not compile \`a\` (lib) due to 1 previous error`;
const checkAs = (tree, agent, output) => spawnSync(process.execPath, [here('crate-check.mjs')], {
  cwd: tree, encoding: 'utf8',
  input: JSON.stringify({ session_id: 'S1', cwd: tree, hook_event_name: 'PostToolUse', tool_name: 'Bash', agent_id: agent, tool_input: { command: 'cargo check -p a' }, tool_response: { stdout: '', stderr: output } }),
});
const markerOf = (tree) => readBroken().find((m) => m.tree === tree);

const owned = sharedCrate();
recordToolWrite(owned, rel('x'), 'hx', Date.now() - 9000, 'S1|agentA');
recordToolWrite(owned, rel('y'), 'hy', Date.now() - 1000, 'S1|agentB');
const ownedCheck = checkAs(owned, 'agentB', failIn('x'));
expect('an error in the file writer A edited names A, not the crate\'s newest editor B', markerOf(owned)?.writer, 'S1|agentA');
expect('the checking writer B hears A is the one it waits on', ownedCheck.status === 2 && /writer S1\|agentA/.test(ownedCheck.stderr) ? 1 : 0, 1);

const shared = sharedCrate();
recordToolWrite(shared, rel('x'), 'hx', Date.now() - 9000, 'S1|agentA');
recordToolWrite(shared, rel('y'), 'hy', Date.now() - 1000, 'S1|agentB');
const sharedCheck = checkAs(shared, 'agentA', failIn('z'));
expect('an error in a file no writer edited, with two writers editing the crate, is unattributed', markerOf(shared)?.writer, '');
expect('the unattributed marker says so and names neither writer', /unattributed/.test(blockedText([markerOf(shared)])) && !/agent[AB]/.test(blockedText([markerOf(shared)])) ? 1 : 0, 1);
expect('control: the checking writer\'s own failure over an unattributed crate is not blamed on the other writer', /agentB/.test(sharedCheck.stderr) ? 1 : 0, 0);

const sole = sharedCrate();
recordToolWrite(sole, rel('x'), 'hx', Date.now() - 9000, 'S1|agentA');
checkAs(sole, 'agentB', failIn('z'));
expect('control: one writer holding the crate\'s edits is named for an error in an untouched file', markerOf(sole)?.writer, 'S1|agentA');

const marker = { ...markerOf(owned), checker: 'S1|agentB' };
const stopText = culpritText([marker]);
expect('the stop message names the crate and does not offer the checker as the breaker', /crates[\\/]a/.test(stopText) && /which only reports it/.test(stopText) && !/found by/.test(stopText) ? 1 : 0, 1);
expect('the stop message of the checker\'s own marker carries no checker note', /only reports it/.test(culpritText([{ ...marker, writer: 'S1|agentB' }])) ? 1 : 0, 0);

finish();
