// commit-foreign counts a submodule pointer a shell git call of the session moved as the session's own (KIT-T961): a
// checkout, switch, pull, merge, reset or submodule update, from inside the submodule or from the superproject. A pointer
// another session moved, or one nobody's call moved, is still refused, and so is an ordinary file.
// Run: node hooks/commit-foreign-submodule-move.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, repo, tmpDir } from '../test-harness.mjs';

const report = reporter('commit-foreign-submodule-move');
const { done } = report;
const ok = (name, cond, detail = '') => { report.ok(name, cond); if (!cond && detail) console.log(`        ${detail}`); };
const MSG = 'implements KIT-T961';
const slash = (path) => path.replace(/\\/g, '/');

try {
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('submodule-move-state-'), CLAUDE_KIT_HOLDERS_DIR: tmpDir('submodule-move-holders-') };

  // A parent repo pinning `sub` at its second commit; `adoptedSub` seeds .ai in the submodule's origin.
  const fixture = (adoptedSub) => {
    const origin = identify(repo());
    if (adoptedSub) {
      mkdirSync(join(origin, '.ai'));
      writeFileSync(join(origin, '.ai', 'config.yml'), 'uat:\n  default: none\n');
    }
    // The changing file sits in a folder, so a checkout leaves the submodule's own directory time alone.
    mkdirSync(join(origin, 'src'));
    writeFileSync(join(origin, 'src', 'field.rs'), 'pub fn field() -> u32 { 1 }\n');
    git(['add', '--', '.'], origin);
    git(['commit', '-q', '-m', 'first'], origin);
    const first = git(['rev-parse', 'HEAD'], origin).trim();
    writeFileSync(join(origin, 'src', 'field.rs'), 'pub fn field() -> u32 { 2 }\n');
    git(['commit', '-q', '-a', '-m', 'second'], origin);
    const second = git(['rev-parse', 'HEAD'], origin).trim();
    const parent = identify(adopted(false));
    git(['-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', origin, 'sub'], parent);
    git(['commit', '-q', '-m', 'pin'], parent);
    const sub = join(parent, 'sub');
    identify(sub);
    return { parent, sub, first, second };
  };

  // An unrelated Write gives the session a ledger: a session with none is never judged.
  let writers = 0;
  const startSession = (name, parent) => {
    const file = join(parent, `${name}-${writers++}.rs`);
    const content = 'pub fn own() -> u32 { 1 }\n';
    const payload = { session_id: name, tool_input: { file_path: file, content } };
    hook('pre-write.mjs', payload, parent, env);
    writeFileSync(file, content);
    hook('tool-write-record.mjs', payload, parent, env);
    return name;
  };

  let calls = 0;
  // The two hook events around a shell call, the action standing for the command's effect.
  const shellCall = (session, command, cwd, action) => {
    const call = { session_id: session, tool_use_id: `call-${calls++}`, tool_name: 'Bash', cwd, tool_input: { command } };
    hook('shell-writes.mjs', { ...call, hook_event_name: 'PreToolUse' }, cwd, env);
    action();
    hook('shell-writes.mjs', { ...call, hook_event_name: 'PostToolUse', tool_response: {} }, cwd, env);
  };
  const pinVerdict = (session, { parent, sub }) => {
    git(['add', '--', 'sub'], parent);
    const pinned = git(['rev-parse', '--short=8', 'HEAD'], sub).trim();
    return hook('commit-gate.mjs', { session_id: session, tool_input: { command: `git -C ${slash(parent)} commit -m "${MSG}, pin ${pinned}" -- sub` } }, parent, env);
  };
  const restore = ({ parent, sub, second }) => {
    git(['checkout', '-q', second], sub);
    git(['reset', '-q', '--', 'sub'], parent);
  };
  const refusedForSub = (r) => r.code === 2 && /not written by this session/.test(r.out) && /^ {2}sub$/m.test(r.out);

  const plain = fixture(false);
  const sub = slash(plain.sub);

  const own = startSession('OWN1', plain.parent);
  shellCall(own, `git -C ${sub} checkout ${plain.first}`, plain.parent, () => git(['checkout', '-q', plain.first], plain.sub));
  const ownVerdict = pinVerdict(own, plain);
  ok('a pointer this session moved with git -C <submodule> checkout commits without [commit-foreign]', ownVerdict.code === 0, ownVerdict.out.trim());
  restore(plain);

  const other = startSession('OWNER', plain.parent);
  const reader = startSession('READER', plain.parent);
  shellCall(other, `git -C ${sub} checkout ${plain.first}`, plain.parent, () => git(['checkout', '-q', plain.first], plain.sub));
  const foreign = pinVerdict(reader, plain);
  ok('a pointer another session moved is refused, naming the submodule', refusedForSub(foreign), foreign.out.trim());
  restore(plain);

  const bystander = startSession('BYSTANDER', plain.parent);
  git(['checkout', '-q', plain.first], plain.sub);
  const nobody = pinVerdict(bystander, plain);
  ok('a pointer no shell call of the session moved is refused', refusedForSub(nobody), nobody.out.trim());
  restore(plain);

  const idle = startSession('IDLE', plain.parent);
  git(['checkout', '-q', plain.first], plain.sub);
  shellCall(idle, `git -C ${sub} checkout -- src/field.rs`, plain.parent, () => {});
  const noMove = pinVerdict(idle, plain);
  ok('a checkout of a file that leaves the pointer where another writer put it earns no credit', refusedForSub(noMove), noMove.out.trim());
  restore(plain);

  const inside = startSession('INSIDE', plain.parent);
  shellCall(inside, `git checkout ${plain.first}`, plain.sub, () => git(['checkout', '-q', plain.first], plain.sub));
  const insideVerdict = pinVerdict(inside, plain);
  ok('a checkout run from inside a submodule with no .ai is credited to the session', insideVerdict.code === 0, insideVerdict.out.trim());
  restore(plain);

  const changeDir = startSession('CHDIR', plain.parent);
  shellCall(changeDir, `cd ${sub} && git checkout ${plain.first}`, plain.parent, () => git(['checkout', '-q', plain.first], plain.sub));
  const changeDirVerdict = pinVerdict(changeDir, plain);
  ok('cd <submodule> && git checkout <sha> is credited to the session', changeDirVerdict.code === 0, changeDirVerdict.out.trim());
  restore(plain);

  const updater = startSession('UPDATER', plain.parent);
  shellCall(updater, 'git submodule update --init sub', plain.parent, () => git(['checkout', '-q', plain.first], plain.sub));
  const updateVerdict = pinVerdict(updater, plain);
  ok('git submodule update run in the superproject is credited to the session', updateVerdict.code === 0, updateVerdict.out.trim());
  restore(plain);

  const subagent = startSession('MAIN', plain.parent);
  const agentCall = { session_id: subagent, agent_id: 'agentPin', tool_use_id: 'agent-call', tool_name: 'Bash', cwd: plain.parent, tool_input: { command: `git -C ${sub} reset --hard ${plain.first}` } };
  hook('shell-writes.mjs', { ...agentCall, hook_event_name: 'PreToolUse' }, plain.parent, env);
  git(['reset', '-q', '--hard', plain.first], plain.sub);
  hook('shell-writes.mjs', { ...agentCall, hook_event_name: 'PostToolUse', tool_response: {} }, plain.parent, env);
  const agentVerdict = pinVerdict(subagent, plain);
  ok('a pointer a subagent of the session moved is the session\'s own', agentVerdict.code === 0, agentVerdict.out.trim());
  restore(plain);

  const rider = startSession('RIDER', plain.parent);
  shellCall(rider, `git -C ${sub} checkout ${plain.first}`, plain.parent, () => git(['checkout', '-q', plain.first], plain.sub));
  writeFileSync(join(plain.parent, 'stray.rs'), 'pub fn stray() -> u32 { 1 }\n');
  git(['add', '--', 'stray.rs'], plain.parent);
  git(['add', '--', 'sub'], plain.parent);
  const pinned = git(['rev-parse', '--short=8', 'HEAD'], plain.sub).trim();
  const mixed = hook('commit-gate.mjs', { session_id: rider, tool_input: { command: `git -C ${slash(plain.parent)} commit -m "${MSG}, pin ${pinned}" -- sub stray.rs` } }, plain.parent, env);
  ok('an ordinary file the session never wrote is still refused beside its own pointer, and the pointer is not named', mixed.code === 2 && /^ {2}stray\.rs$/m.test(mixed.out) && !/^ {2}sub$/m.test(mixed.out), mixed.out.trim());

  const withAi = fixture(true);
  const aiSession = startSession('AI1', withAi.parent);
  shellCall(aiSession, `git -C ${slash(withAi.sub)} checkout ${withAi.first}`, withAi.parent, () => git(['checkout', '-q', withAi.first], withAi.sub));
  const aiVerdict = pinVerdict(aiSession, withAi);
  ok('the same move in a submodule that carries .ai is credited', aiVerdict.code === 0, aiVerdict.out.trim());
} finally {
  cleanup();
  done();
}
