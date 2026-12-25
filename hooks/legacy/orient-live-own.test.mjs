// orient live agents of this project (KIT-D200, KIT-T2016): when an over-budget orientation shrinks the machine-wide LIVE
// agents list to its header, an agent of this project that has no in-flight roster row (a synchronous dispatch is
// recorded only when its result lands) still shows, in an In-flight block, so it is never lost from both.
// Run: node hooks/orient-live-own.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ENV, adopted, cleanup, git, hook, reporter } from '../test-harness.mjs';
import { projectSlug } from '../orphan-shells.mjs';

const { ok, done } = reporter('orient-live-own');
const OTHERS = 3;

try {
  const d = adopted(false);
  git(['config', 'user.email', 't@t'], d);
  git(['config', 'user.name', 't'], d);
  git(['commit', '--allow-empty', '-q', '-m', 'seed'], d);
  const top = git(['rev-parse', '--show-toplevel'], d).trim();
  const live = (project, id, description) => {
    const dir = join(ENV.CLAUDE_HOME, 'projects', project, 'sess-live', 'subagents');
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, `agent-${id}.meta.json`), JSON.stringify({ agentType: 'general-purpose', description, model: 'opus' }));
    writeFileSync(join(dir, `agent-${id}.jsonl`), `${JSON.stringify({ type: 'user', message: { role: 'user', content: `[job: fix] ${description}` } })}\n`);
  };
  for (let i = 0; i < OTHERS; i += 1) live(`D--dev-other-project-${i}`, `a0ther${i}0000000${i}`, `other session work number ${i} with a long brief`);
  live(projectSlug(top), 'a0wnsync00000001', 'own synchronous probe');
  live(projectSlug(top), 'a0wnroster000002', 'own background audit');
  hook('agent-roster.mjs', { hook_event_name: 'PostToolUse', tool_name: 'Task', tool_input: { description: 'own background audit', subagent_type: 'general-purpose', model: 'opus', run_in_background: true }, tool_response: { agent_id: 'a0wnroster000002' } }, d);

  const out = hook('orient.mjs', { hook_event_name: 'SessionStart' }, d).out;
  ok('the orientation is over budget: the LIVE agents list is shrunk to its header', /--- LIVE agents on this machine[^\n]*\n  … \(\+\d+ lines\)/.test(out));
  ok('other sessions\' agents are not listed', !out.includes('a0ther00'));
  ok('this project\'s roster agent stays in the In-flight block', /a0wnroster000002  in-flight .*own background audit/.test(out));
  ok('this project\'s live agent with no roster row still shows', /--- In-flight agents: live in this project, no dispatch row[^\n]*\n[^\n]*a0wnsync[^\n]*own synchronous probe/.test(out));
  ok('negative: the roster agent is not listed twice as a no-row agent', !/no dispatch row[^\n]*\n(?:  [^\n]*\n)*[^\n]*a0wnrost/.test(out));
} finally {
  cleanup();
}
done();
