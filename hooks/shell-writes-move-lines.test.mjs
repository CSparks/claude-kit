// The files a move-lines call wrote are the calling session's, in every repo the move touches (KIT-T2152): it may commit
// them and discard or remove the source it emptied. Controls: another session's later change, a source that held another
// writer's uncommitted edit, a file another session wrote inside the call's window, a same-named scratch script.
// Run: node hooks/shell-writes-move-lines.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, finish, makeRepo } from './dispatch-guard-harness.mjs';
import { deleteRefusal } from './lib/owns-untracked-file.mjs';
import { gitRoot } from './lib/paths.mjs';
import { writerId } from './lib/tool-writes.mjs';
import { sessionWrites } from './turn-writes.mjs';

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
function project() {
  const lib = makeRepo();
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
  return { game: gitRoot(game), fw: gitRoot(join(game, 'fw')) };
}

let callId = 0;
const window = (session, cwd, command) => {
  const input = { session_id: session, tool_use_id: `call${++callId}`, tool_name: 'Bash', tool_input: { command } };
  return {
    pre: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PreToolUse', ...input }),
    post: () => hook('shell-writes.mjs', cwd, { hook_event_name: 'PostToolUse', ...input, tool_response: {} }),
  };
};
const move = (session, cwd, args, during = () => {}) => {
  const call = window(session, cwd, `move-lines ${args}`);
  call.pre();
  const ran = spawnSync(process.execPath, [MOVE, ...args.split(' ')], { cwd, encoding: 'utf8' });
  during();
  call.post();
  return ran;
};
const gate = (session, cwd, command) => hook('source-shell-gate.mjs', cwd, { session_id: session, tool_name: 'Bash', tool_input: { command } }, GATE_ENV).status;
const commit = (session, tree, ...rels) => {
  git(tree, 'reset', '-q');
  git(tree, 'add', '--', ...rels);
  return hook('commit-gate.mjs', tree, { session_id: session, tool_input: { command: `git -C ${tree} commit -m "implements KIT-T2152"` } }).status;
};
const has = (tree, session, rel) => (sessionWrites(tree, session).has(rel) ? 1 : 0);

// Every line of a game file moves into the submodule.
const p = project();
const ran = move('SA', p.game, 'car.js 1-2=fw/car.js');
expect(`the move ran (${ran.stderr})`, ran.status, 0);
expect('the emptied source is kept by default', existsSync(join(p.game, 'car.js')) ? readFileSync(join(p.game, 'car.js'), 'utf8').length : -1, 0);
expect('the source is credited to the caller', has(p.game, 'SA', 'car.js'), 1);
expect('the destination is credited in the submodule', has(p.fw, 'SA', 'car.js'), 1);
expect('the submodule pin is credited in the game repo', has(p.game, 'SA', 'fw'), 1);
expect('the caller may git rm -f the emptied source', gate('SA', p.game, 'git rm -f car.js'), 0);
expect('the caller may git restore it', gate('SA', p.game, 'git restore -- car.js'), 0);
expect('control: another session may not', gate('SB', p.game, 'git rm -f car.js'), 2);
expect('the caller commits the source', commit('SA', p.game, 'car.js'), 0);
expect('the caller commits the new file in the submodule', commit('SA', p.fw, 'car.js'), 0);
git(p.fw, 'reset', '-q');
writeFileSync(join(p.game, 'car.js'), 'export const theirs = 3;\n');
expect('control: a later change by another writer is refused again', gate('SA', p.game, 'git rm -f car.js'), 2);

// A source that held another writer's uncommitted edit.
const dirty = project();
writeFileSync(join(dirty.game, 'bus.js'), `${BODY}export const theirs = 3;\n`);
const beforeMove = window('SB', dirty.game, 'node edit.js');
beforeMove.pre();
writeFileSync(join(dirty.game, 'bus.js'), `${BODY}export const theirs = 4;\n`);
beforeMove.post();
move('SA', dirty.game, 'bus.js 1-3=fw/bus.js');
expect('control: the caller may not discard a source another writer had edited', gate('SA', dirty.game, 'git rm -f bus.js'), 2);
expect('control: ...nor own the file that took those lines', deleteRefusal(dirty.fw, 'bus.js', writerId('SA', '')) ? 1 : 0, 1);
expect('the caller does own a file it made from a clean source', deleteRefusal(p.fw, 'car.js', writerId('SA', '')) ? 1 : 0, 0);

// --remove-empty deletes the source it emptied.
const gone = project();
const removed = move('SA', gone.game, '--remove-empty car.js 1-2=fw/car.js');
expect(`--remove-empty ran (${removed.stderr})`, removed.status, 0);
expect('--remove-empty deletes the emptied source', existsSync(join(gone.game, 'car.js')) ? 1 : 0, 0);
expect('the removal is credited to the caller', has(gone.game, 'SA', 'car.js'), 1);
expect('the caller commits the removal', commit('SA', gone.game, 'car.js'), 0);
const partial = move('SA', gone.game, '--remove-empty bus.js 1=fw/bus.js');
expect('control: --remove-empty keeps a source that still has lines', partial.status === 0 && existsSync(join(gone.game, 'bus.js')) ? 1 : 0, 1);

// What the call did not write is not its own.
const wide = project();
move('SA', wide.game, 'car.js 1-2=fw/car.js', () => writeFileSync(join(wide.fw, 'base.js'), 'export const base = 9;\n'));
expect('control: a submodule file another writer changed during the call is not credited', has(wide.fw, 'SA', 'base.js'), 0);
const refused = project();
move('SA', refused.game, 'car.js 1-9=fw/car.js', () => writeFileSync(join(refused.game, 'car.js'), 'export const theirs = 5;\n'));
expect('control: a refused move credits no ownership of the source', gate('SA', refused.game, 'git rm -f car.js'), 2);

const impostor = project();
const fake = window('SA', impostor.game, `node ${join(scratch, 'move-lines.mjs').replace(/\\/g, '/')} car.js 1-2=fw/car.js`);
fake.pre();
writeFileSync(join(impostor.fw, 'car.js'), BODY);
fake.post();
expect('control: a scratch script named move-lines.mjs credits nothing in the submodule', has(impostor.fw, 'SA', 'car.js'), 0);

finish();
