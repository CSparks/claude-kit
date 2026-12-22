// What move-lines wrote is the calling session's, in every repo the move touches (KIT-T2152): the verb records who may
// claim each file as it acts, and the hooks credit those records alone. Controls: another session's or agent's work, a
// source holding another writer's uncommitted edit, a change between the read and the write, a missing ledger, wrapped
// and staged-rename spellings, and a scratch script of the same name.
// Run: node hooks/shell-writes-move-lines.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, finish, makeRepo } from './dispatch-guard-harness.mjs';
import { deleteRefusal } from './lib/owns-untracked-file.mjs';
import { gitRoot } from './lib/paths.mjs';
import { hashOf, recordToolWrite, writerId } from './lib/tool-writes.mjs';
import { recordSessionPath, sessionWrites } from './turn-writes.mjs';
import { moveLines } from '../scripts/move-lines.mjs';

const scratch = mkdtempSync(join(tmpdir(), 'sml-'));
process.env.CLAUDE_KIT_TURN_STATE = join(scratch, 'state');
process.env.CLAUDE_KIT_HOLDERS_DIR = join(scratch, 'holders');
process.env.CLAUDE_KIT_REGISTRY = join(scratch, 'registry.json');
writeFileSync(process.env.CLAUDE_KIT_REGISTRY, JSON.stringify({ projects: {} }));
// The fixtures live in the OS temp dir, which the shell gate does not judge: point its temp dir elsewhere.
const elsewhere = mkdtempSync(join(tmpdir(), 'sml-temp-'));
const GATE_ENV = { ...process.env, TEMP: elsewhere, TMP: elsewhere, TMPDIR: elsewhere };

const MOVE = fileURLToPath(new URL('../scripts/move-lines.mjs', import.meta.url)).replace(/\\/g, '/');
const git = (tree, ...args) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', '-c', 'protocol.file.allow=always', ...args], { cwd: tree, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
const hook = (name, cwd, input, env = process.env) => spawnSync(process.execPath, [fileURLToPath(new URL(`./${name}`, import.meta.url))], { cwd, env, encoding: 'utf8', input: JSON.stringify(input) });
const BODY = 'export const a = 1;\nexport const b = 2;\n';

// A game repo with a source file, and a framework repo mounted in it as a submodule.
function project({ libName = 'fw' } = {}) {
  const lib = makeRepo();
  writeFileSync(join(lib, 'package.json'), JSON.stringify({ name: libName }));
  writeFileSync(join(lib, 'base.js'), 'export const base = 0;\n');
  mkdirSync(join(lib, '.ai'), { recursive: true });
  writeFileSync(join(lib, '.ai', 'config.yml'), 'key: LIB\n');
  git(lib, 'add', '-A');
  git(lib, 'commit', '-qm', 'lib');
  const game = makeRepo();
  writeFileSync(join(game, 'car.js'), BODY);
  writeFileSync(join(game, 'bus.js'), BODY);
  git(game, 'submodule', 'add', '-q', lib.replace(/\\/g, '/'), 'fw');
  git(game, 'add', '-A');
  git(game, 'commit', '-qm', 'init');
  // The ledgers are keyed by the root as git spells it, which a temp path may not be.
  const trees = { game: gitRoot(game), fw: gitRoot(join(game, 'fw')) };
  // commit-gate judges no path of a session that wrote nothing in the tree, so the session starts with one write.
  for (const tree of Object.values(trees)) recordSessionPath(tree, 'seed.js', 'SA');
  return trees;
}

let callId = 0;
const window = (session, cwd, command, agent) => {
  const input = { session_id: session, ...(agent ? { agent_id: agent } : {}), tool_use_id: `call${++callId}`, tool_name: 'Bash', tool_input: { command } };
  return {
    pre: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PreToolUse', ...input }),
    post: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PostToolUse', ...input, tool_response: {} }),
  };
};
// The verb as the harness runs it: the session id is in its environment.
const verb = (session, cwd, line, env = {}) => spawnSync(process.execPath, [MOVE, ...line.split(' ')], { cwd, encoding: 'utf8', env: { ...process.env, CLAUDE_CODE_SESSION_ID: session, ...env } });
const move = (session, cwd, line, { command = `move-lines ${line}`, env, agent } = {}) => {
  const call = window(session, cwd, command, agent);
  call.pre();
  const ran = verb(session, cwd, line, env);
  call.post();
  return ran;
};
// Another session changes a file by shell: the change is theirs and uncommitted.
const theirEdit = (tree, rel, text = `${BODY}export const theirs = 3;\n`) => {
  const call = window('SB', tree, 'node edit.js');
  call.pre();
  writeFileSync(join(tree, rel), text);
  call.post();
};
const gate = (session, cwd, command) => hook('source-shell-gate.mjs', cwd, { session_id: session, tool_name: 'Bash', tool_input: { command } }, GATE_ENV).status;
const commit = (session, tree, ...rels) => {
  git(tree, 'reset', '-q');
  git(tree, 'add', '--', ...rels);
  return hook('commit-gate.mjs', tree, { session_id: session, tool_input: { command: `git -C "${tree}" commit -m "move [no-log: fixture]"` } }).status;
};
const has = (tree, session, rel) => (sessionWrites(tree, session).has(rel) ? 1 : 0);
const owns = (tree, rel, writer = writerId('SA', '')) => (deleteRefusal(tree, rel, writer) === 'other-writer' || deleteRefusal(tree, rel, writer) === 'unrecorded' ? 0 : 1);
const size = (tree, rel) => (existsSync(join(tree, rel)) ? readFileSync(join(tree, rel), 'utf8').length : -1);

// Every line of a committed game file moves into the submodule.
const p = project();
const ran = move('SA', p.game, 'car.js 1-2=fw/car.js');
expect(`the move ran (${ran.stderr})`, ran.status, 0);
expect('the emptied source is kept by default', size(p.game, 'car.js'), 0);
expect('the source is credited to the caller', has(p.game, 'SA', 'car.js'), 1);
expect('the destination is credited in the submodule', has(p.fw, 'SA', 'car.js'), 1);
expect('the submodule pin is credited in the game repo', has(p.game, 'SA', 'fw'), 1);
expect('the caller may git rm -f the emptied source', gate('SA', p.game, 'git rm -f car.js'), 0);
expect('the caller may git restore it', gate('SA', p.game, 'git restore -- car.js'), 0);
expect('control: another session may not', gate('SB', p.game, 'git rm -f car.js'), 2);
expect('the caller owns the new file', owns(p.fw, 'car.js'), 1);
expect('the caller commits the source', commit('SA', p.game, 'car.js'), 0);
expect('the caller commits the new file in the submodule', commit('SA', p.fw, 'car.js'), 0);
git(p.fw, 'reset', '-q');
writeFileSync(join(p.game, 'car.js'), 'export const theirs = 3;\n');
expect('control: a later change by another writer is refused again', gate('SA', p.game, 'git rm -f car.js'), 2);

// A source that held another writer's uncommitted edit.
const dirty = project();
theirEdit(dirty.game, 'bus.js');
move('SA', dirty.game, 'bus.js 1-3=fw/bus.js');
expect('control: the caller may not discard a source another writer had edited', gate('SA', dirty.game, 'git rm -f bus.js'), 2);
expect('control: ...nor own the file that took those lines', owns(dirty.fw, 'bus.js'), 0);
expect('control: ...nor commit that source', commit('SA', dirty.game, 'bus.js'), 2);
expect('control: ...nor commit the file that took the other writer\'s line', commit('SA', dirty.fw, 'bus.js'), 2);

const dirtyGone = project();
theirEdit(dirtyGone.game, 'bus.js');
const kept = move('SA', dirtyGone.game, '--remove-empty bus.js 1-3=fw/bus.js');
expect('--remove-empty leaves such a source empty', size(dirtyGone.game, 'bus.js'), 0);
expect('...and says why', /NOT removed/.test(kept.stdout) ? 1 : 0, 1);
expect('control: ...crediting the caller nothing', has(dirtyGone.game, 'SA', 'bus.js') + has(dirtyGone.fw, 'SA', 'bus.js'), 0);

// A staged rename carries no credit across: the source stays, so there is nothing to rename.
const renamed = project();
theirEdit(renamed.game, 'car.js');
const staged = window('SA', renamed.game, 'move-lines --remove-empty car.js 1-3=van.js && git add -A');
staged.pre();
verb('SA', renamed.game, '--remove-empty car.js 1-3=van.js');
git(renamed.game, 'add', '-A');
staged.post();
expect('control: move then git add -A credits no file of it', has(renamed.game, 'SA', 'van.js') + has(renamed.game, 'SA', 'car.js'), 0);
expect('control: ...and the caller may not commit the other writer\'s line', commit('SA', renamed.game, 'van.js', 'car.js'), 2);

// The state folder redirected away from the hooks: the verb sees no write of the session, the hooks see no record.
const blind = project();
theirEdit(blind.game, 'car.js');
const away = { CLAUDE_KIT_TURN_STATE: join(scratch, 'redirected') };
move('SA', blind.game, '--remove-empty car.js 1-3=fw/car.js', { env: away });
expect('control: with the ledger redirected the source stays', size(blind.game, 'car.js'), 0);
expect('control: ...and nothing is credited', has(blind.game, 'SA', 'car.js') + has(blind.fw, 'SA', 'car.js') + owns(blind.fw, 'car.js'), 0);
const blindClean = project();
move('SA', blindClean.game, '--remove-empty car.js 1-2=fw/car.js', { env: away });
expect('control: a committed source moved with no record is credited to no one', has(blindClean.fw, 'SA', 'car.js') + owns(blindClean.fw, 'car.js'), 0);

// The session's own uncommitted write is accounted for; another agent's or session's is not this caller's.
const own = project();
const mine = `${BODY}export const mine = 1;\n`;
writeFileSync(join(own.game, 'car.js'), mine);
recordToolWrite(own.game, 'car.js', hashOf(mine), Date.now(), writerId('SA', ''));
move('SA', own.game, '--remove-empty car.js 1-3=fw/car.js');
expect('a source the caller\'s own tool wrote is removed', size(own.game, 'car.js'), -1);
expect('...and both files are the caller\'s', has(own.game, 'SA', 'car.js') + has(own.fw, 'SA', 'car.js') + owns(own.fw, 'car.js'), 3);
const sibling = project();
writeFileSync(join(sibling.game, 'car.js'), mine);
recordToolWrite(sibling.game, 'car.js', hashOf(mine), Date.now(), writerId('SA', 'agent-b'));
move('SA', sibling.game, 'car.js 1-3=fw/car.js');
expect('control: a source another agent of the session wrote is not the caller\'s', has(sibling.fw, 'SA', 'car.js') + owns(sibling.fw, 'car.js'), 0);

// Another writer's edit lands before the move reads the file.
const raced = (label, { file, line, setup = () => {} }) => {
  const at = project();
  setup(at);
  const call = window('SA', at.game, `move-lines ${line}`);
  call.pre();
  writeFileSync(join(at.game, file), `${readFileSync(join(at.game, file), 'utf8')}export const theirs = 7;\n`);
  const moved = verb('SA', at.game, line);
  call.post();
  expect(`${label}: the move ran (${moved.stderr})`, moved.status, 0);
  return at;
};
const bySource = raced('edited source', { file: 'car.js', line: 'car.js 1-3=fw/car.js' });
expect('control: an edit landing in the source before the move credits no new file', has(bySource.fw, 'SA', 'car.js'), 0);
expect('control: ...nor the source', has(bySource.game, 'SA', 'car.js'), 0);
expect('control: ...the caller may not discard the source', gate('SA', bySource.game, 'git rm -f car.js'), 2);
expect('control: ...nor commit the file holding their line', commit('SA', bySource.fw, 'car.js'), 2);
const goneRaced = raced('edited source, removed', { file: 'car.js', line: '--remove-empty car.js 1-3=fw/car.js' });
expect('control: ...nor remove it', size(goneRaced.game, 'car.js'), 0);
const byDest = raced('edited destination', { file: 'bus.js', line: '--append car.js 1-2=bus.js' });
expect('control: an edit landing in an appended destination credits it to no one', has(byDest.game, 'SA', 'bus.js'), 0);
expect('control: ...and the caller may not discard it', gate('SA', byDest.game, 'git rm -f bus.js'), 2);

// A change between the read and the write writes nothing.
const late = project();
const said = [];
const status = moveLines(['car.js', '1-2=fw/car.js'], {
  cwd: late.game, out: { write: () => {} }, err: { write: (s) => said.push(s) }, env: { CLAUDE_CODE_SESSION_ID: 'SA' },
  beforeWrite: () => writeFileSync(join(late.game, 'car.js'), `${BODY}export const late = 1;\n`),
});
expect('control: a file changed after the read refuses the move', status === 1 && /changed while/.test(said.join()) && !existsSync(join(late.fw, 'car.js')) ? 1 : 0, 1);

// Two moves of one call: the second reads what the first wrote.
const twice = project();
const both = window('SA', twice.game, 'move-lines car.js 1=fw/car.js && move-lines car.js 1=fw/more.js');
both.pre();
for (const line of ['car.js 1=fw/car.js', 'car.js 1=fw/more.js']) verb('SA', twice.game, line);
both.post();
expect('two moves of one source in one call are both the caller\'s', has(twice.fw, 'SA', 'car.js') + has(twice.fw, 'SA', 'more.js'), 2);
expect('...and the caller may discard the source they emptied', gate('SA', twice.game, 'git rm -f car.js'), 0);

// Another session moves in the caller's window.
const theirs = project();
const open = window('SA', theirs.game, 'move-lines car.js 1-2=fw/car.js');
open.pre();
verb('SB', theirs.game, 'car.js 1=fw/car.js');
open.post();
expect('control: another session\'s move in the window is not the caller\'s', has(theirs.fw, 'SA', 'car.js') + has(theirs.game, 'SA', 'car.js'), 0);
const over = project();
const second = window('SA', over.game, 'move-lines car.js 1-2=fw/car.js');
second.pre();
verb('SA', over.game, 'car.js 1-2=fw/car.js');
verb('SB', over.game, '--append bus.js 1=fw/car.js');
second.post();
expect('control: a file another session appended to afterwards is not the caller\'s', has(over.fw, 'SA', 'car.js') + owns(over.fw, 'car.js'), 0);

// Another session rewrites the moved file inside its own call, in a kit checkout, where its hold refuses the commit.
const later = project({ libName: 'claude-kit' });
move('SA', later.game, 'car.js 1-2=fw/car.js');
expect('the caller commits it while no one else holds it', commit('SA', later.fw, 'car.js'), 0);
git(later.fw, 'reset', '-q');
hook('holder-beat.mjs', later.fw, { session_id: 'SB', tool_input: { file_path: join(later.fw, 'base.js'), old_string: 'base', new_string: 'base' } });
theirEdit(later.fw, 'car.js', 'export const theirs = 6;\n');
expect('control: a file another session rewrote afterwards is refused at commit', commit('SA', later.fw, 'car.js'), 2);

// The spellings calls really take.
const spelled = (label, command, line = 'car.js 1-2=fw/car.js') => {
  const at = project();
  const other = makeRepo();
  const call = window('SA', other, command.replace('TREE', `"${at.game.replace(/\\/g, '/')}"`));
  call.pre();
  verb('SA', at.game, line);
  call.post();
  expect(`${label}: the caller commits the new file`, commit('SA', at.fw, 'car.js'), 0);
  expect(`${label}: the caller may discard the emptied source`, gate('SA', at.game, 'git rm -f car.js'), 0);
};
const LINE = 'car.js 1-2=fw/car.js';
spelled('behind a cd', `cd TREE && move-lines ${LINE}`);
spelled('piped', `cd TREE && move-lines ${LINE} 2>&1 | tail -5`);
spelled('redirected', `cd TREE && move-lines ${LINE} > out.txt 2>&1`);
spelled('node on the script', `cd TREE && node ${MOVE} ${LINE}`);
spelled('inside a wrapper', `cd TREE && bash -c "move-lines ${LINE}"`);
for (const command of [`move-lines ${LINE} 2>&1 | tail -5`, `move-lines ${LINE} > out.txt 2>&1`]) {
  expect(`the shell gate lets \`${command}\` through`, gate('SA', project().game, command), 0);
}

// Removals of a source holding another writer's edit, however the command is spelled.
const removal = (label, command, file = 'car.js') => {
  const at = project();
  theirEdit(at.game, 'car.js');
  if (!existsSync(join(at.game, file))) return;
  move('SA', at.game, `--remove-empty ${file} 1-3=fw/car.js`, { command });
  expect(`control: ${label}: the source is not removed`, size(at.game, 'car.js'), 0);
  expect(`control: ${label}: nor credited`, has(at.game, 'SA', 'car.js'), 0);
};
removal('plain', 'move-lines --remove-empty car.js 1-3=fw/car.js');
removal('another spelling of the name', 'move-lines --remove-empty CAR.js 1-3=fw/car.js', 'CAR.js');
removal('inside a wrapper', 'bash -c "move-lines --remove-empty car.js 1-3=fw/car.js"');
removal('untrusted quoting', 'echo "unclosed && move-lines --remove-empty car.js 1-3=fw/car.js');

// --remove-empty deletes a committed source it emptied.
const gone = project();
const removed = move('SA', gone.game, '--remove-empty car.js 1-2=fw/car.js');
expect(`--remove-empty ran (${removed.stderr})`, removed.status, 0);
expect('--remove-empty deletes the emptied source', size(gone.game, 'car.js'), -1);
expect('the removal is credited to the caller', has(gone.game, 'SA', 'car.js'), 1);
expect('the caller commits the removal', commit('SA', gone.game, 'car.js'), 0);
const partial = move('SA', gone.game, '--remove-empty bus.js 1=fw/bus.js');
expect('control: --remove-empty keeps a source that still has lines', partial.status === 0 && existsSync(join(gone.game, 'bus.js')) ? 1 : 0, 1);

// What the call did not write is not its own.
const wide = project();
const around = window('SA', wide.game, 'move-lines car.js 1-2=fw/car.js');
around.pre();
verb('SA', wide.game, 'car.js 1-2=fw/car.js');
writeFileSync(join(wide.fw, 'base.js'), 'export const base = 9;\n');
around.post();
expect('control: a submodule file another writer changed during the call is not credited', has(wide.fw, 'SA', 'base.js'), 0);

const impostor = project();
const fake = window('SA', impostor.game, `node ${join(scratch, 'move-lines.mjs').replace(/\\/g, '/')} car.js 1-2=fw/car.js`);
fake.pre();
writeFileSync(join(impostor.fw, 'car.js'), BODY);
fake.post();
expect('control: a scratch script named move-lines.mjs credits nothing in the submodule', has(impostor.fw, 'SA', 'car.js'), 0);

finish();
