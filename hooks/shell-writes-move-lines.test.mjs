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
import { recordSessionPath, sessionWrites } from './turn-writes.mjs';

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
  return hook('commit-gate.mjs', tree, { session_id: session, tool_input: { command: `git -C "${tree}" commit -m "move [no-log: fixture]"` } }).status;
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

expect('control: ...nor commit that source', commit('SA', dirty.game, 'bus.js'), 2);
expect('control: ...nor commit the file that took the other writer\'s line', commit('SA', dirty.fw, 'bus.js'), 2);
const dirtyGone = project();
const theirs = window('SB', dirtyGone.game, 'node edit.js');
theirs.pre();
writeFileSync(join(dirtyGone.game, 'bus.js'), `${BODY}export const theirs = 4;\n`);
theirs.post();
move('SA', dirtyGone.game, '--remove-empty bus.js 1-3=fw/bus.js');
expect('control: removing such a source credits the caller nothing', has(dirtyGone.game, 'SA', 'bus.js') + has(dirtyGone.fw, 'SA', 'bus.js'), 0);

// Another session rewrites the moved file inside its own call, in a kit checkout, where its hold refuses the commit.
const later = project({ libName: 'claude-kit' });
move('SA', later.game, 'car.js 1-2=fw/car.js');
expect('the caller commits it while no one else holds it', commit('SA', later.fw, 'car.js'), 0);
git(later.fw, 'reset', '-q');
hook('holder-beat.mjs', later.fw, { session_id: 'SB', tool_input: { file_path: join(later.fw, 'base.js'), old_string: 'base', new_string: 'base' } });
const rewrite = window('SB', later.fw, 'node rewrite.js');
rewrite.pre();
writeFileSync(join(later.fw, 'car.js'), 'export const theirs = 6;\n');
rewrite.post();
expect('control: a file another session rewrote afterwards is refused at commit', commit('SA', later.fw, 'car.js'), 2);

// The spellings calls really take: behind a cd from another repo, piped or redirected, and node on the script.
const spelled = (label, command, args) => {
  const at = project();
  const away = makeRepo();
  const call = window('SA', away, command.replace('TREE', `"${at.game.replace(/\\/g, '/')}"`));
  call.pre();
  spawnSync(process.execPath, [MOVE, ...args.split(' ')], { cwd: at.game, encoding: 'utf8' });
  call.post();
  expect(`${label}: the caller commits the new file`, commit('SA', at.fw, 'car.js'), 0);
  expect(`${label}: the caller may discard the emptied source`, deleteRefusal(at.game, 'car.js', writerId('SA', '')) === 'tracked' ? gate('SA', at.game, 'git rm -f car.js') : 1, 0);
};
const ARGS = 'car.js 1-2=fw/car.js';
spelled('behind a cd', `cd TREE && move-lines ${ARGS}`, ARGS);
spelled('piped', `cd TREE && move-lines ${ARGS} 2>&1 | tail -5`, ARGS);
spelled('redirected', `cd TREE && move-lines ${ARGS} > out.txt 2>&1`, ARGS);
spelled('node on the script', `cd TREE && node ${MOVE} ${ARGS}`, ARGS);
for (const command of [`move-lines ${ARGS} 2>&1 | tail -5`, `move-lines ${ARGS} > out.txt 2>&1`]) {
  expect(`the shell gate lets \`${command}\` through`, gate('SA', project().game, command), 0);
}

// Another writer's edit lands between the check before the call and the move reading the file.
const raced = (label, { file, flags = '', setup = () => {}, args }) => {
  const at = project();
  setup(at);
  const call = window('SA', at.game, `move-lines ${flags}${args}`);
  call.pre();
  writeFileSync(join(at.game, file), `${readFileSync(join(at.game, file), 'utf8')}export const theirs = 7;\n`);
  const moved = spawnSync(process.execPath, [MOVE, ...`${flags}${args}`.split(' ')], { cwd: at.game, encoding: 'utf8' });
  call.post();
  expect(`${label}: the move ran (${moved.stderr})`, moved.status, 0);
  return at;
};
const bySource = raced('edited source', { file: 'car.js', args: 'car.js 1-3=fw/car.js' });
expect('control: an edit landing in the source before the move credits no new file', has(bySource.fw, 'SA', 'car.js'), 0);
expect('control: ...nor the source', has(bySource.game, 'SA', 'car.js'), 0);
expect('control: ...the caller may not discard the source', gate('SA', bySource.game, 'git rm -f car.js'), 2);
expect('control: ...nor commit the file holding their line', commit('SA', bySource.fw, 'car.js'), 2);
const goneRaced = raced('edited source, removed', { file: 'car.js', flags: '--remove-empty ', args: 'car.js 1-3=fw/car.js' });
expect('control: ...nor claim its removal', has(goneRaced.game, 'SA', 'car.js') + has(goneRaced.fw, 'SA', 'car.js'), 0);
const byDest = raced('edited destination', { file: 'bus.js', args: '--append car.js 1-2=bus.js' });
expect('control: an edit landing in an appended destination credits it to no one', has(byDest.game, 'SA', 'bus.js'), 0);
expect('control: ...and the caller may not discard it', gate('SA', byDest.game, 'git rm -f bus.js'), 2);

// One plainly parsed move, matched by one run: anything else in the window credits nothing.
const runs = (command, ...lines) => {
  const at = project();
  const call = window('SA', at.game, command);
  call.pre();
  for (const line of lines) spawnSync(process.execPath, [MOVE, ...line.split(' ')], { cwd: at.game, encoding: 'utf8' });
  call.post();
  return at;
};
const nothing = (label, at, ...rels) => expect(label, rels.reduce((n, rel) => n + has(at.fw, 'SA', rel), has(at.game, 'SA', 'car.js')), 0);
nothing('control: another session\'s different move in the window is not the caller\'s',
  runs('move-lines car.js 1-2=fw/car.js', 'car.js 1=fw/car.js'), 'car.js');
nothing('control: a second run on a file of the call credits nothing',
  runs('move-lines car.js 1-2=fw/car.js', 'car.js 1-2=fw/car.js', '--append bus.js 1=fw/car.js'), 'car.js');
nothing('control: two moves in one command are not credited',
  runs('move-lines car.js 1=fw/car.js && move-lines car.js 1=fw/more.js', 'car.js 1=fw/car.js', 'car.js 1=fw/more.js'), 'car.js', 'more.js');

// A source holding another writer's edit, removed by a move the hook cannot credit: the removal is nobody's to claim.
const removal = (label, command, file = 'car.js') => {
  const at = project();
  const other = window('SB', at.game, 'node edit.js');
  other.pre();
  writeFileSync(join(at.game, 'car.js'), `${BODY}export const theirs = 8;\n`);
  other.post();
  if (!existsSync(join(at.game, file))) return;
  const call = window('SA', at.game, command);
  call.pre();
  const moved = spawnSync(process.execPath, [MOVE, '--remove-empty', file, '1-3=fw/car.js'], { cwd: at.game, encoding: 'utf8' });
  call.post();
  expect(`${label}: the source was removed (${moved.stderr})`, existsSync(join(at.game, 'car.js')) ? 1 : 0, 0);
  expect(`control: ${label}: its removal is not credited`, has(at.game, 'SA', 'car.js'), 0);
};
removal('plain', 'move-lines --remove-empty car.js 1-3=fw/car.js');
removal('another spelling of the name', 'move-lines --remove-empty CAR.js 1-3=fw/car.js', 'CAR.js');
removal('inside a wrapper', 'bash -c "move-lines --remove-empty car.js 1-3=fw/car.js"');
removal('untrusted quoting', 'echo "unclosed && move-lines --remove-empty car.js 1-3=fw/car.js');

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
