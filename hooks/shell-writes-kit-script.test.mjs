// A file a published kit script is known to write is the session's that ran it (KIT-T2147, KIT-T2148): the checkout holder and
// commit-gate never credit it to another session whose shell call overlapped, and a script run from another repo owns what it wrote
// in the kit checkout. Only a call that is that one script counts, and only for the script's own output paths.
// Controls: a file the other session itself wrote, an unrelated file in a real script call's window, a compound command, a
// same-named script that is not the published one, a later edit.
// Run: node hooks/shell-writes-kit-script.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, finish, makeRepo } from './dispatch-guard-harness.mjs';
import { kitCheckout } from './lib/kit-script-writes.mjs';
import { sessionWrites } from './turn-writes.mjs';

const scratch = mkdtempSync(join(tmpdir(), 'sks-'));
process.env.CLAUDE_KIT_TURN_STATE = join(scratch, 'state');
process.env.CLAUDE_KIT_HOLDERS_DIR = join(scratch, 'holders');
process.env.CLAUDE_KIT_RUNTIME = join(scratch, 'runtime');
process.env.CLAUDE_KIT_REGISTRY = join(scratch, 'registry.json');

const published = join(process.env.CLAUDE_KIT_RUNTIME, 'abc1234', 'scripts');
mkdirSync(published, { recursive: true });
writeFileSync(join(published, 'model-refresh.mjs'), '// kit script\n');
symlinkSync(join(process.env.CLAUDE_KIT_RUNTIME, 'abc1234'), join(process.env.CLAUDE_KIT_RUNTIME, 'current'), 'junction');
const SCRIPT = join(process.env.CLAUDE_KIT_RUNTIME, 'current', 'scripts', 'model-refresh.mjs').replace(/\\/g, '/');
const NOT_PUBLISHED = join(scratch, 'model-refresh.mjs').replace(/\\/g, '/');

const git = (tree, ...args) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', ...args], { cwd: tree, stdio: 'ignore' });
const hook = (name, cwd, input) => spawnSync(process.execPath, [fileURLToPath(new URL(`./${name}`, import.meta.url))], { cwd, encoding: 'utf8', input: JSON.stringify(input) });

const kit = makeRepo();
writeFileSync(join(kit, 'package.json'), JSON.stringify({ name: 'claude-kit' }));
writeFileSync(join(kit, 'b.js'), 'export const x = 1;\n');
git(kit, 'add', '-A');
git(kit, 'commit', '-qm', 'init');
mkdirSync(join(kit, 'research'));
const other = makeRepo();
writeFileSync(join(scratch, 'registry.json'), JSON.stringify({ projects: { 'claude-kit': kit } }));

const noteOf = (day) => `research/models-2026-12-0${day}.md`;
let callId = 0;
const call = (session, cwd, command) => {
  const id = `call${++callId}`;
  const input = { session_id: session, tool_use_id: id, tool_input: { command } };
  return { pre: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PreToolUse', ...input }), post: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PostToolUse', ...input, tool_response: {} }) };
};
const beat = (session) => hook('holder-beat.mjs', kit, { session_id: session, tool_input: { file_path: join(kit, 'b.js'), old_string: 'x', new_string: 'x' } });
const commit = (session, rel) => {
  git(kit, 'reset', '-q');
  git(kit, 'add', rel);
  return hook('commit-gate.mjs', kit, { session_id: session, tool_input: { command: `git -C ${kit} commit -m "implements KIT-T2147"` } }).status;
};
const write = (rel, text) => writeFileSync(join(kit, rel), text);

// The script ran in the kit checkout; the other session's call encloses it and ends last.
beat('SK');
let outer = call('SK', kit, 'node scratch.js');
let script = call('SA', kit, `node ${SCRIPT}`);
outer.pre(); script.pre();
write(noteOf(1), '# note 1\n');
script.post(); outer.post();
expect('the script session commits its note though another session\'s call overlapped it', commit('SA', noteOf(1)), 0);

// The other session's call ends first.
outer = call('SK', kit, 'node scratch.js');
script = call('SA', kit, `node ${SCRIPT}`);
outer.pre(); script.pre();
write(noteOf(2), '# note 2\n');
outer.post(); script.post();
expect('same, the overlapping call ended before the script call', commit('SA', noteOf(2)), 0);

// The script ran in another repo and wrote the kit checkout.
outer = call('SK', kit, 'node scratch.js');
script = call('SA', other, `node ${SCRIPT}`);
outer.pre(); script.pre();
write(noteOf(3), '# note 3\n');
script.post(); outer.post();
expect('a script run from another repo owns what it wrote in the kit checkout', commit('SA', noteOf(3)), 0);

// Controls.
outer = call('SK', kit, 'node scratch.js');
outer.pre();
write(noteOf(4), '# note 4 by the other session\n');
outer.post();
expect('control: a file the other session wrote with no script call still blocks the script session', commit('SA', noteOf(4)), 2);

outer = call('SK', kit, 'node scratch.js');
script = call('SA', kit, `node ${SCRIPT}`);
outer.pre(); script.pre();
write('research/unrelated.md', '# the other session wrote this inside the script call\n');
script.post(); outer.post();
expect('control: an unrelated file the other session wrote inside a real script call keeps its hold', commit('SA', 'research/unrelated.md'), 2);

outer = call('SK', other, 'node scratch.js');
script = call('SA', other, `node ${SCRIPT}`);
outer.pre(); script.pre();
write('research/unrelated-kit.md', '# written in the kit checkout during a script run from another repo\n');
script.post(); outer.post();
expect('control: a script run from another repo credits no file of the kit checkout outside its outputs', sessionWrites(kitCheckout(), 'SA').has('research/unrelated-kit.md') ? 1 : 0, 0);
expect('control: ...and does credit its output', sessionWrites(kitCheckout(), 'SA').has(noteOf(3)) ? 1 : 0, 1);

outer = call('SK', kit, 'node scratch.js');
script = call('SA', kit, `node ${SCRIPT} && echo done`);
outer.pre(); script.pre();
write(noteOf(5), '# note 5\n');
script.post(); outer.post();
expect('control: a compound command that holds the script sheds nothing', commit('SA', noteOf(5)), 2);

outer = call('SK', kit, 'node scratch.js');
script = call('SA', kit, `node ${NOT_PUBLISHED}`);
outer.pre(); script.pre();
write(noteOf(6), '# note 6\n');
script.post(); outer.post();
expect('control: a script that is not the published one does not shed the other session\'s credit', commit('SA', noteOf(6)), 2);

outer = call('SK', kit, 'node scratch.js');
script = call('SA', kit, `node ${SCRIPT}`);
outer.pre(); script.pre();
write(noteOf(7), '# note 7\n');
script.post(); outer.post();
write(noteOf(7), `${readFileSync(join(kit, noteOf(7)), 'utf8')}edited later by hand\n`);
const later = call('SK', kit, 'node scratch.js');
later.pre();
write(noteOf(7), '# note 7 rewritten by the other session\n');
later.post();
expect('control: a later change of the file by the other session holds it again', commit('SA', noteOf(7)), 2);

finish();
