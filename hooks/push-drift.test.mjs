// push-drift (KIT-T1447): a push of a repo whose checked-out submodule is not at the commit HEAD records is refused, naming
// the order: submodule push (exact sha), pin commit, then this push. Main thread and subagents alike. A pin commit chained
// before the push with && is judged in place of HEAD; any chain that cannot be read for certain is judged against HEAD (KIT-T1639).
// Run: node hooks/push-drift.test.mjs

import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, repo, tmpDir } from './test-harness.mjs';
import { chainedPins } from './lib/chain-pins.mjs';
import { pushChains } from './lib/upstream-policy.mjs';
import { gitRoot } from './lib.mjs';

const { ok, done } = reporter('push-drift');

try {
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('drift-state-'), CLAUDE_KIT_HOLDERS_DIR: tmpDir('drift-holders-') };
  const bare = tmpDir('drift-bare-');
  git(['init', '-q', '--bare', '-b', 'main'], bare);
  const seed = identify(repo());
  writeFileSync(join(seed, 'lib.rs'), 'pub fn lib() -> u32 { 1 }\n');
  git(['add', '--', 'lib.rs'], seed);
  git(['commit', '-q', '-m', 'seed'], seed);
  git(['push', '-q', bare, 'HEAD:main'], seed);

  const parent = identify(adopted(false));
  git(['-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', bare, 'sub'], parent);
  git(['commit', '-q', '-m', 'add the submodule'], parent);
  const sub = identify(join(parent, 'sub'));
  const base = git(['rev-parse', 'HEAD'], sub).trim();
  git(['fetch', '-q', 'origin'], sub);

  const gate = (command, cwd = parent, extra = {}) => hook('upstream-gate.mjs', { session_id: 'D1', tool_name: 'Bash', tool_input: { command }, ...extra }, cwd, env);
  const push = (cwd = parent) => gate(`git -C "${parent}" push`, cwd);
  const commitInSub = (n) => {
    writeFileSync(join(sub, 'lib.rs'), `pub fn lib() -> u32 { ${n} }\n`);
    git(['commit', '-q', '-am', `framework change ${n}`], sub);
    return git(['rev-parse', 'HEAD'], sub).trim();
  };

  ok('control: a pointer that matches the checkout passes', push().code === 0);

  const ahead = commitInSub(2);
  const aheadBlock = push();
  ok('a checkout ahead of an unpushed pointer is refused with the check id and the triage line', aheadBlock.code === 2 && aheadBlock.out.includes('id: push-drift') && aheadBlock.out.includes('BLOCK TRIAGE') && aheadBlock.out.includes('.claude-kit-ignore.yaml'));
  ok('the block names the recorded and the checked-out sha in full', aheadBlock.out.includes(base) && aheadBlock.out.includes(ahead) && aheadBlock.out.includes('unpushed work'));
  const subPush = aheadBlock.out.indexOf(`push origin ${ahead}:main`);
  const pinCommit = aheadBlock.out.indexOf('commit -m "Pin sub to');
  ok('the order is submodule push (exact sha), then the pin commit, then push again', subPush > 0 && pinCommit > subPush && aheadBlock.out.indexOf('push this repo again') > pinCommit);
  ok('a bare git push from inside the repo is refused too', gate('git push', parent).code === 2);
  ok('the git -C form from another directory is refused', gate(`git -C "${parent}" push origin main`, tmpDir('drift-away-')).code === 2);
  ok('a subagent push is refused as the main thread is', gate(`git -C "${parent}" push`, parent, { agent_id: 'sub1' }).code === 2);
  ok('a push after a cd is refused', gate(`cd "${parent}" && git push origin main`, tmpDir('drift-cd-')).code === 2);
  const unpinned = gate('git add -- sub && git commit -m "Pin sub" && git push origin main');
  ok('a chained pin commit to a submodule commit on no remote is refused (KIT-T1639)', unpinned.code === 2 && /remote does not have|unpushed work/.test(unpinned.out));

  git(['push', '-q', 'origin', 'HEAD:main'], sub);
  git(['fetch', '-q', 'origin'], sub);
  const pushedDrift = push();
  ok('an uncommitted pointer to a pushed commit is still refused', pushedDrift.code === 2 && /pushed commit the pointer does not name/.test(pushedDrift.out));
  ok('with the submodule already pushed the steps start with the pin commit', !pushedDrift.out.includes('push the submodule first') && /1\. commit the pin/.test(pushedDrift.out));

  const chained = (command, cwd = parent) => gate(command, cwd).code;
  ok('a chained add, pin commit and push is judged against the pointer the commit records (KIT-T1639)', chained('git add -- sub && git commit -m "Pin sub" && git push origin main') === 0);
  ok('the chained pin passes through git -C from another directory', chained(`git -C "${parent}" add -- sub && git -C "${parent}" commit -m pin && git -C "${parent}" push`, tmpDir('drift-chain-')) === 0);
  ok('the chained pin passes after a cd', chained(`cd "${parent}" && git add -- sub && git commit -m pin && git push`, tmpDir('drift-chain-cd-')) === 0);
  ok('a commit with the submodule as its pathspec passes', chained('git commit -m pin -- sub && git push') === 0);
  ok('a commit -a passes', chained('git commit -am pin && git push') === 0);
  ok('a commit message read from a file passes', chained('git add -- sub && git commit -F msg.txt && git push') === 0);
  ok('a commit message read through a heredoc passes', chained(`git add -- sub && git commit -m "$(cat <<'EOF'\nPin sub && git push\n\nbody\nEOF\n)" && git push origin main`) === 0);
  ok('a message substitution that runs git is refused', chained('git add -- sub && git commit -m "$(git -C sub commit -qam x)" && git push') === 2);
  ok('a chain joined by ; is refused: a failed commit still pushes', chained('git add -- sub ; git commit -m pin ; git push') === 2);
  ok('a chain joined by || is refused', chained('git add -- sub && git commit -m pin || git push') === 2);
  ok('a commit in another repo is refused', chained(`git add -- sub && git -C "${sub}" commit -m x && git push`) === 2);
  ok('a pin commit that stages another path is refused', chained('git add -- other && git commit -m x && git push') === 2);
  ok('a commit with nothing staged is refused', chained('git commit -m x && git push') === 2);
  ok('a commit whose pathspec omits the submodule is refused', chained('git commit -m x -- other && git push') === 2);
  ok('a dry-run commit is refused', chained('git add -- sub && git commit --dry-run -m x && git push') === 2);
  ok('a dry-run add is refused', chained('git add -n -- sub && git commit -m x && git push') === 2);
  ok('another command in the chain is refused: it may move the checkout', chained('git add -- sub && node bump.mjs && git commit -m x && git push') === 2);
  ok('a chain inside bash -c is refused', chained('bash -c "git add -- sub && git commit -m x && git push"') === 2);
  const stub = { resolveDir: (from, to) => resolve(from, to), remotes: () => [], defaultRemote: () => '', ghResolved: () => '' };
  const pinOf = (command) => chainedPins(gitRoot(parent), pushChains(command, parent, stub)[0].prior, gitRoot)?.get('sub');
  ok('the pin read from the chain is the checked-out sha, not a pass by failing open', pinOf('git add -- sub && git commit -m pin && git push') === ahead && pinOf(`git commit -m "$(cat <<'EOF'\nx\nEOF\n)" -- sub && git push`) === ahead);
  ok('control: an add cut off by ; leaves the recorded pin; an unreadable chain gives none', pinOf('git add -- sub ; git commit -m pin && git push') === base && pinOf('git add -p && git commit -m pin && git push') === undefined);

  git(['add', '--', 'sub'], parent);
  ok('a staged but uncommitted pointer is still refused', push().code === 2);
  ok('a staged pointer with a chained plain commit passes', chained('git commit -m pin && git push') === 0);
  git(['commit', '-q', '-m', `Pin sub to ${ahead.slice(0, 8)}`], parent);
  ok('the pin committed to the pushed sha passes', push().code === 0);

  git(['checkout', '-q', base], sub);
  const behind = push();
  ok('a checkout behind the recorded pointer is refused with the restoring command', behind.code === 2 && /submodule update -- sub/.test(behind.out) && /BEHIND/.test(behind.out));
  git(['checkout', '-q', 'main'], sub);
  ok('control: back at the recorded commit it passes', push().code === 0);

  commitInSub(3);
  ok('unpushed work again blocks', push().code === 2);
  const ignoreFile = join(parent, '.claude-kit-ignore.yaml');
  writeFileSync(ignoreFile, 'wait-poll:\n  - sub\n');
  ok('an exclusion of another check does not lift it', push().code === 2);
  writeFileSync(ignoreFile, 'push-drift:\n  - sub\n');
  ok('negative control: the check excluded for the submodule path lets the push through', push().code === 0);
  writeFileSync(ignoreFile, 'push-drift:\n  - other/**\n');
  ok('an exclusion of another path does not lift it', push().code === 2);
  writeFileSync(ignoreFile, '');
  ok('the trailing marker in the command lifts it', gate(`git -C "${parent}" push # claude-kit-ignore push-drift`).code === 0);

  const plain = identify(repo());
  writeFileSync(join(plain, 'a.rs'), 'pub fn a() -> u32 { 1 }\n');
  git(['add', '--', 'a.rs'], plain);
  git(['commit', '-q', '-m', 'a'], plain);
  ok('control: a repo without a submodule pushes unaffected', gate('git push', plain).code === 0);
  ok('malformed stdin fails open', hook('upstream-gate.mjs', 'not an object', parent, env).code === 0);
  ok('the gate is still wired for Bash and PowerShell', (() => {
    const wiring = JSON.parse(readFileSync(join(import.meta.dirname, 'hooks.json'), 'utf8'));
    const entry = wiring.hooks.PreToolUse.find((e) => e.hooks.some((h) => h.command.includes('upstream-gate')));
    return !!entry && /\bBash\b/.test(entry.matcher) && /\bPowerShell\b/.test(entry.matcher);
  })());
} finally {
  cleanup();
  done();
}
