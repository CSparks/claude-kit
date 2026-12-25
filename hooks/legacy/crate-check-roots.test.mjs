#!/usr/bin/env node
// crate-check.test (KIT-T1722): a writer's cargo checks are one record whichever repo the hook process stood in. A crate in a
// submodule is edited under the submodule's root; the check runs with the hook in the submodule or in the superproject; the
// stop gate, in either, sees the check. Run: node hooks/crate-check-roots.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, finish, gitTop } from '../dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'ccr-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'ccr-holders-'));
const { recordToolWrite } = await import('../lib/tool-writes.mjs');
const { checkTrees, outermostRoot } = await import('../lib/check-roots.mjs');

const git = (cwd, ...a) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'protocol.file.allow=always', ...a], { cwd, stdio: 'ignore' });
const subDir = mkdtempSync(join(tmpdir(), 'ccr-sub-'));
git(subDir, 'init', '-q');
const sub = gitTop(subDir);
writeFileSync(join(sub, 'README.md'), 'framework\n');
git(sub, 'add', '-A');
git(sub, 'commit', '-qm', 'init');
const parentDir = mkdtempSync(join(tmpdir(), 'ccr-parent-'));
git(parentDir, 'init', '-q');
const parent = gitTop(parentDir);
git(parent, 'submodule', 'add', '-q', sub, 'rapid-game');
const inner = join(parent, 'rapid-game');
for (const dir of [parent, inner]) mkdirSync(join(dir, '.ai'), { recursive: true });
const crate = join(inner, 'crates', 't');
mkdirSync(join(crate, 'src'), { recursive: true });
writeFileSync(join(crate, 'Cargo.toml'), '[package]\nname = "t"\nversion = "0.1.0"\nedition = "2021"\n');
writeFileSync(join(crate, 'src', 'lib.rs'), 'pub fn f() {}\n');
const REL = 'crates/t/src/lib.rs';

const hookIn = (cwd, payload) => spawnSync(process.execPath, [fileURLToPath(new URL('./crate-check.mjs', import.meta.url))], { cwd, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', cwd: crate, ...payload }) });
const check = (cwd, agent) => hookIn(cwd, { hook_event_name: 'PostToolUse', tool_name: 'Bash', agent_id: agent, tool_input: { command: 'cargo check -p t' }, tool_response: { stdout: '', stderr: '    Finished `dev` profile in 0.4s' } });
const stop = (cwd, agent) => hookIn(cwd, { hook_event_name: 'SubagentStop', agent_id: agent });
const editedAt = (agent, offsetMs) => recordToolWrite(inner, REL, `hash-${agent}`, Date.now() + offsetMs, `S1|${agent}`);

expect('the outermost root of a submodule is its superproject', outermostRoot(inner).replace(/\\/g, '/').toLowerCase(), parent.replace(/\\/g, '/').toLowerCase());
expect('a superproject is its own outermost root', outermostRoot(parent).replace(/\\/g, '/').toLowerCase(), parent.replace(/\\/g, '/').toLowerCase());
expect('the check trees of the submodule root hold the superproject and itself, once each', checkTrees(inner).length, 2);

editedAt('agentIn', -5000);
expect('control: an edit with no check is unverified at stop', stop(parent, 'agentIn').status, 2);
check(inner, 'agentIn');
expect('a check run with the hook inside the submodule is seen by a stop run in the superproject', stop(parent, 'agentIn').status, 0);
expect('and by a stop run inside the submodule', stop(inner, 'agentIn').status, 0);

editedAt('agentOut', -5000);
check(parent, 'agentOut');
expect('a check run with the hook in the superproject is seen by a stop run inside the submodule', stop(inner, 'agentOut').status, 0);

editedAt('agentSplit', -9000);
check(inner, 'agentSplit');
editedAt('agentSplit', -3000);
check(parent, 'agentSplit');
expect('checks split over both roots: the newest covers the last edit wherever it was recorded', stop(inner, 'agentSplit').status, 0);
editedAt('agentSplit', 3000);
expect('control: an edit after the newest check is unverified again', stop(parent, 'agentSplit').status, 2);

finish();
