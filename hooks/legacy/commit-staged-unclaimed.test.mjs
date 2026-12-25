// A bare `git commit` takes the whole shared index: a staged path the committing writer neither claims nor names is refused while
// another writer is live, and the refusal prints the commit by explicit path (KIT-T1717). A staged deletion leaves no write claim,
// so the claim check alone let it ride. Run: node hooks/commit-staged-unclaimed.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('commit-staged-unclaimed');

try {
  const holders = tmpDir('commit-staged-holders-');
  process.env.CLAUDE_KIT_HOLDERS_DIR = holders;
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('commit-staged-state-'), CLAUDE_KIT_HOLDERS_DIR: holders };
  const { claimFile, releaseAgent } = await import('../lib/checkout-holder.mjs');
  const target = identify(adopted(false));
  const tree = git(['rev-parse', '--show-toplevel'], target).trim();
  const head = () => git(['rev-parse', 'HEAD'], target).trim();
  const abs = (rel) => join(target, rel);
  const body = (n) => `pub fn f_${n}() -> u32 { ${n} }\n`;
  const written = (rel, n) => {
    mkdirSync(dirname(abs(rel)), { recursive: true });
    writeFileSync(abs(rel), body(n));
    hook('pre-write.mjs', { session_id: 'S1', tool_input: { file_path: abs(rel), content: body(n) } }, target, env);
  };
  const verdict = (agent, command) => hook('commit-gate.mjs', { session_id: 'S1', ...(agent ? { agent_id: agent } : {}), tool_input: { command } }, target, env);
  const MSG = 'implements KIT-T1717';
  const BLOCK = 'staged path(s) this commit takes that you do not claim';

  written('src/anchor.rs', 0);
  written('src/gone.rs', 1);
  git(['add', '--', 'src/anchor.rs', 'src/gone.rs'], target);
  git(['commit', '-q', '-m', 'anchor'], target);

  written('src/mine.rs', 2);
  git(['add', '--', 'src/mine.rs'], target);
  git(['rm', '-q', '--', 'src/gone.rs'], target);
  claimFile({ tree, session: 'S1', agent: 'agentRoads', label: 'roads agent', rel: 'src/anchor.rs', head: head() });
  claimFile({ tree, session: 'S1', agent: 'agentTerrain', label: 'terrain agent', rel: 'src/mine.rs', head: head() });

  const bare = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}"`);
  ok('a bare commit that would take a staged deletion no live writer claims is refused', bare.code === 2 && bare.out.includes(BLOCK), bare.out.trim());
  ok('the refusal names the staged deletion', bare.out.includes('src/gone.rs'), bare.out.trim());
  ok('the refusal does not name the committer\'s own claimed file as foreign', !/^ {2}src\/mine\.rs/m.test(bare.out), bare.out.trim());
  ok('the refusal prints the commit by explicit path over the committer\'s own file', /git commit -m "<message>" -- src\/mine\.rs\n/.test(bare.out), bare.out.trim());
  ok('the refusal says an unclaimed path is named after -- when it is the committer\'s own', /name it after `--`/.test(bare.out), bare.out.trim());

  const all = verdict('agentTerrain', `git -C ${target} commit -a -m "${MSG}"`);
  ok('commit -a takes the same index and is refused the same way', all.code === 2 && all.out.includes(BLOCK) && all.out.includes('src/gone.rs'), all.out.trim());

  const byPath = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}" -- src/mine.rs`);
  ok('control: a commit by explicit path over the committer\'s own file passes', byPath.code === 0, byPath.out.trim());
  const byPathDeletion = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}" -- src/gone.rs`);
  ok('control: naming the deleted path after -- passes', byPathDeletion.code === 0, byPathDeletion.out.trim());
  const named = verdict('agentTerrain', `git -C ${target} add -- src/gone.rs && git -C ${target} commit -m "${MSG}"`);
  ok('control: a path the same command adds is named, so the bare commit passes', named.code === 0, named.out.trim());
  const escaped = verdict('agentTerrain', `git -C ${target} commit -m "${MSG} [commit-foreign: the deletion is mine]"`);
  ok('control: [commit-foreign: reason] lifts the refusal', escaped.code === 0, escaped.out.trim());

  claimFile({ tree, session: 'S1', agent: 'agentTerrain', label: 'terrain agent', rel: 'src/gone.rs', head: head() });
  const claimed = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}"`);
  ok('control: once the committer claims the deletion too, the bare commit passes', claimed.code === 0, claimed.out.trim());

  releaseAgent('agentTerrain');
  claimFile({ tree, session: 'S1', agent: 'agentTerrain', label: 'terrain agent', rel: 'src/mine.rs', head: head() });
  git(['reset', '-q', '--', 'src/gone.rs'], target);
  const clean = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}"`);
  ok('control: a bare commit whose whole staged set the committer claims passes beside a live writer', clean.code === 0, clean.out.trim());

  git(['rm', '-q', '--cached', '--', 'src/gone.rs'], target);
  releaseAgent('agentRoads');
  const alone = verdict('agentTerrain', `git -C ${target} commit -m "${MSG}"`);
  ok('control: with no other live writer an unclaimed staged path does not block', alone.code === 0 && !alone.out.includes(BLOCK), alone.out.trim());
} finally {
  cleanup();
  done();
}
