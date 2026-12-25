// A writer commits its own hunks of a file that also holds another writer's unstaged line: the hunks are staged with
// `git apply --cached`, and `[staged-patch: <patch>]` lets the bare commit through only while the index holds exactly
// that patch (KIT-T1912). Run: node hooks/commit-staged-patch.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('commit-staged-patch');

try {
  const holders = tmpDir('commit-patch-holders-');
  process.env.CLAUDE_KIT_HOLDERS_DIR = holders;
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('commit-patch-state-'), CLAUDE_KIT_HOLDERS_DIR: holders };
  const { claimFile } = await import('../lib/checkout-holder.mjs');
  const target = identify(adopted(false));
  git(['config', 'core.autocrlf', 'false'], target);
  const tree = git(['rev-parse', '--show-toplevel'], target).trim();
  const abs = (rel) => join(target, rel);
  const rows = (first, last) => [first, ...Array.from({ length: 12 }, (_, i) => `row ${i}`), last].join('\n') + '\n';
  const write = (rel, text) => writeFileSync(abs(rel), text);
  const verdict = (command) => hook('commit-gate.mjs', { session_id: 'S1', agent_id: 'agentTerrain', tool_input: { command } }, target, env);
  const MSG = 'implements KIT-T1912';

  write('shared.md', rows('head', 'tail'));
  write('other.md', 'other\n');
  git(['add', '--', 'shared.md', 'other.md'], target);
  git(['commit', '-q', '-m', 'anchor'], target);

  const patch = join(tmpDir('commit-patch-file-'), 'mine.patch');
  write('shared.md', rows('head', 'tail mine'));
  writeFileSync(patch, `${git(['diff', '--', 'shared.md'], target).replace(/\r\n/g, '\n').trimEnd()}\n`);
  write('shared.md', rows('head theirs', 'tail mine'));
  git(['apply', '--cached', patch], target);
  claimFile({ tree, session: 'S1', agent: 'agentRoads', label: 'roads agent', rel: 'shared.md', head: git(['rev-parse', 'HEAD'], target).trim() });
  const marked = `git -C ${target} commit -m "${MSG} [staged-patch: ${patch.replace(/\\/g, '/')}]"`;

  const bare = verdict(`git -C ${target} commit -m "${MSG}"`);
  ok('a bare commit without the marker is refused and told the staged-patch route', bare.code === 2 && /\[staged-patch: <patch>\]/.test(bare.out), bare.out.trim());
  const passed = verdict(marked);
  ok('the marker passes an index that holds exactly the patch', passed.code === 0, passed.out.trim());
  const byPath = verdict(`${marked} -- shared.md`);
  ok('the marker is refused on a commit by path', byPath.code === 2 && /must be bare/.test(byPath.out), byPath.out.trim());
  const chained = verdict(`git -C ${target} add -u && ${marked}`);
  ok('the marker is refused when the same command changes the index', chained.code === 2, chained.out.trim());
  const missing = verdict(`git -C ${target} commit -m "${MSG} [staged-patch: no-such.patch]"`);
  ok('a patch that cannot be read is refused', missing.code === 2 && /cannot be read/.test(missing.out), missing.out.trim());

  git(['add', '--', 'shared.md'], target);
  const wider = verdict(marked);
  ok('another writer\'s line staged beside the patch is refused', wider.code === 2 && /differs from the patch in: shared\.md/.test(wider.out), wider.out.trim());

  git(['reset', '-q', '--', 'shared.md'], target);
  git(['apply', '--cached', patch], target);
  write('other.md', 'other changed\n');
  git(['add', '--', 'other.md'], target);
  const extra = verdict(marked);
  ok('another file staged beside the patch is refused', extra.code === 2 && /differs from the patch in: other\.md/.test(extra.out), extra.out.trim());
} finally {
  cleanup();
  done();
}
