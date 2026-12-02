// KIT-T1721: a `git mv` credits the writer that held the moved file, never another live agent of the session whose own shell
// call (a long build) was running at the time. A moves src/a.rs to src/b.rs while C's call overlaps: A's next write of b.rs
// passes, B's is refused naming A, and C holds neither path.
// Run: node hooks/holder-git-mv-claims.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, finish, makeRepo } from './dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'gmv-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'gmv-holders-'));
process.env.CLAUDE_KIT_BUILD_SLOT_DIR = mkdtempSync(join(tmpdir(), 'gmv-slots-'));

const { liveClaimants } = await import('./lib/checkout-holder.mjs');

const SESSION = 'S1';
const git = (tree, ...a) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', ...a], { cwd: tree, stdio: 'ignore' });
const hook = (tree, script, input) => spawnSync(process.execPath, [fileURLToPath(new URL(script, import.meta.url))], { cwd: tree, encoding: 'utf8', input: JSON.stringify(input) });
let calls = 0;

function scenario(name, order) {
  const tree = makeRepo();
  writeFileSync(join(tree, 'package.json'), JSON.stringify({ name: 'claude-kit' }));
  mkdirSync(join(tree, 'src'));
  writeFileSync(join(tree, 'src', 'a.rs'), 'fn a() {}\n');
  git(tree, 'add', '-A');
  git(tree, 'commit', '-qm', 'init');

  const write = (agent, rel) => {
    writeFileSync(join(tree, rel), `fn w${(calls += 1)}() {}\n`);
    return hook(tree, './holder-beat.mjs', { session_id: SESSION, agent_id: agent, agent_type: 'claude-kit:agent', tool_input: { file_path: join(tree, rel) } });
  };
  const shell = (agent, id, phase, command) => hook(tree, './shell-writes.mjs', { hook_event_name: phase, session_id: SESSION, agent_id: agent, tool_use_id: id, tool_input: { command }, ...(phase === 'PostToolUse' ? { tool_response: {} } : {}) });

  expect(`${name}: A writes src/a.rs`, write('agentA', 'src/a.rs').status, 0);
  shell('agentC', 'c1', 'PreToolUse', 'cargo build');
  shell('agentA', 'a1', 'PreToolUse', 'git mv src/a.rs src/b.rs');
  git(tree, 'mv', 'src/a.rs', 'src/b.rs');
  const post = { a: () => shell('agentA', 'a1', 'PostToolUse', 'git mv src/a.rs src/b.rs'), c: () => shell('agentC', 'c1', 'PostToolUse', 'cargo build') };
  for (const who of order) post[who]();

  const heldBy = (rel) => liveClaimants(realpathSync.native(tree)).filter((c) => Object.hasOwn(c.claims || {}, rel)).map((c) => c.agent).sort().join(',');
  expect(`${name}: only A holds src/b.rs`, heldBy('src/b.rs'), 'agentA');
  expect(`${name}: only A holds src/a.rs`, heldBy('src/a.rs'), 'agentA');
  expect(`${name}: A writes the file it moved`, write('agentA', 'src/b.rs').status, 0);
  const refused = write('agentB', 'src/b.rs');
  expect(`${name}: B writing src/b.rs is refused`, refused.status, 2);
  expect(`${name}: the refusal names A and not C`, /agent agentA/.test(refused.stderr) && !/agent agentC/.test(refused.stderr) ? 1 : 0, 1);
  expect(`${name}: control: B writing another file passes`, write('agentB', 'src/other.rs').status, 0);
}

scenario('the other call ends last', ['a', 'c']);
scenario('the other call ends first', ['c', 'a']);

finish();
