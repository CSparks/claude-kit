// pin-sha with a variable in a same-command `git add` (KIT-T1562): a pathspec built from a variable the command itself
// provably assigns (`P=crates/p && git add -- $P/a.rs`) is read as the path bash expands it to, so an add of named files
// does not count as staging an unstaged submodule pointer; a variable that names the pointer, one the gate cannot prove,
// and a pointer already staged still block. Run: node hooks/pin-sha-variable-add.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, repo, tmpDir } from '../test-harness.mjs';
import { sameCommandAdds } from './lib/commit-files.mjs';

const { ok, done } = reporter('pin-sha-variable-add');

try {
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('pinvar-state-'), CLAUDE_KIT_HOLDERS_DIR: tmpDir('pinvar-holders-') };
  const bare = tmpDir('pinvar-bare-');
  git(['init', '-q', '--bare', '-b', 'main'], bare);
  const seed = identify(repo());
  writeFileSync(join(seed, 'lib.rs'), 'pub fn lib() -> u32 { 1 }\n');
  git(['add', '--', 'lib.rs'], seed);
  git(['commit', '-q', '-m', 'seed'], seed);
  git(['push', '-q', bare, 'HEAD:main'], seed);

  const parent = identify(adopted(false));
  writeFileSync(join(parent, '.ai', 'config.yml'), 'uat:\n  default: none\n');
  git(['-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', bare, 'sub'], parent);
  mkdirSync(join(parent, 'crates', 'p'), { recursive: true });
  writeFileSync(join(parent, 'crates', 'p', 'a.rs'), 'pub fn a() -> u32 { 1 }\n');
  writeFileSync(join(parent, 'crates', 'p', 'b.rs'), 'pub fn b() -> u32 { 1 }\n');
  git(['add', '-A'], parent);
  git(['commit', '-q', '-m', 'add the submodule and the crate'], parent);

  const sub = identify(join(parent, 'sub'));
  writeFileSync(join(sub, 'lib.rs'), 'pub fn lib() -> u32 { 2 }\n');
  git(['commit', '-q', '-am', 'framework change'], sub);
  const edit = () => {
    writeFileSync(join(parent, 'crates', 'p', 'a.rs'), `pub fn a() -> u32 { ${Date.now() % 1000} }\n`);
    writeFileSync(join(parent, 'crates', 'p', 'b.rs'), `pub fn b() -> u32 { ${Date.now() % 1000} }\n`);
  };
  const MSG = 'props: implements KIT-T1562';
  const commit = (command) => hook('commit-gate.mjs', { session_id: 'V1', tool_name: 'Bash', tool_input: { command } }, parent, env);

  ok('the add parser expands a variable the command assigns', sameCommandAdds('P=crates/p && git add -- $P/a.rs $P/b.rs').join() === 'crates/p/a.rs,crates/p/b.rs');
  ok('control: a variable the command does not assign stays a whole-tree add', sameCommandAdds('git add -- $P/a.rs').includes('.'));
  ok('control: a variable assigned twice stays a whole-tree add', sameCommandAdds('P=crates/p && P=sub && git add -- $P/a.rs').includes('.'));
  const ps = (tail) => sameCommandAdds(`$P = 'crates/p'; git add -- ${tail}`, { shell: 'powershell' });
  ok('PowerShell: $P/a.rs and $P\\a.rs expand to the path', ps('$P/a.rs').join() === 'crates/p/a.rs' && ps('$P\\a.rs').join() === 'crates/p\\a.rs');
  for (const tail of ['$P[0]', '$P.Name', '$P::x', '$P(1)', '${P}.Name', '${P}[0]', '$P.Substring(0,3)/a.rs']) {
    ok(`PowerShell: a variable that continues an expression (${tail}) stays a whole-tree add`, ps(tail).includes('.'));
  }

  edit();
  const named = commit(`cd "${parent}" && P=crates/p && git add -- $P/a.rs $P/b.rs 2>/dev/null && git diff --cached --stat | tail -1 && git commit -q -m "${MSG}" && git log --oneline -1`);
  ok('an add of named files through an assigned variable does not count as moving the unstaged pointer', named.code === 0 && !/submodule pointer/.test(named.out), named.out);

  edit();
  const guarded = commit(`F=crates/p; [ ! -s .git/index.lock ] && rm -f .git/index.lock; git add $F/a.rs $F/b.rs 2>/dev/null; git commit -q -m "${MSG}"`);
  ok('a test command before the add leaves its variable readable', guarded.code === 0 && !/submodule pointer/.test(guarded.out), guarded.out);
  const refused = 'F=crates/p; [ ! -s .git/index.lock ] && rm -f .git/index.lock; git add $F/a.rs $F/b.rs docs/n.md 2>/dev/null; git diff --cached --stat | tail -16; git commit -q -F target/m.txt; git log -1 --format=\'%h %s\'';
  ok('the refused command as it was run reads as its named paths', !sameCommandAdds(refused).includes('.') && sameCommandAdds(refused).includes('crates/p/a.rs'));
  ok('control: a double-bracket test, which can assign, still leaves the variable unread', sameCommandAdds('F=crates/p; [[ a -eq b ]] && true; git add $F/a.rs').includes('.'));

  const viaVar = commit(`P=sub && git add -- $P && git commit -q -m "${MSG}"`);
  ok('a variable that names the pointer still blocks', viaVar.code === 2 && /id: pin-sha/.test(viaVar.out));
  ok('control: an add that was read by its paths carries no whole-tree hint', !/read as the whole tree/.test(viaVar.out));
  const unproven = commit(`git add -- $UNSET/a.rs && git commit -q -m "${MSG}"`);
  ok('a variable the gate cannot prove still blocks as a whole-tree add', unproven.code === 2 && /id: pin-sha/.test(unproven.out));
  ok('and the refusal says the add was read as the whole tree, with the way out', /read as the whole tree/.test(unproven.out) && /separate calls/.test(unproven.out));

  git(['add', '--', 'sub'], parent);
  edit();
  const staged = commit(`P=crates/p && git add -- $P/a.rs && git commit -q -m "${MSG}"`);
  ok('a pointer already staged still blocks a commit of named files', staged.code === 2 && /id: pin-sha/.test(staged.out));
} finally {
  cleanup();
  done();
}
