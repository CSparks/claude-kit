// orphan-shells by session (KIT-T2015): the harness writes task output under a hashed project folder
// (`<tmp>/claude/<16 hex>/<session>/tasks`); the lookup finds it by the exact session id, or for a project-wide list by
// the project's own session transcripts, and never lists another session's or another project's shell. A stop that only
// waits for its own shell reports nothing; a finished agent's never-exited shell is reported, and a row found this way
// is never handed to the kill. Run: node hooks/orphan-shells-session.test.mjs

import { mkdirSync, writeFileSync, utimesSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, hook, adopted, reporter, tmpDir, git } from './test-harness.mjs';
import { orphanShells, projectSlug, killable } from './orphan-shells.mjs';
import { readAgents } from './lib.mjs';

const { ok, done } = reporter('orphan-shells-session');
const MIN = 60000;
const AGE_MIN = 90;
const HASH = '47c31c14ed014bde';
const FOREIGN_HASH = '0d9b6885385eb46e';
const SESSION = '11111111-aaaa-4bbb-8ccc-000000000001';
const SIBLING = '22222222-aaaa-4bbb-8ccc-000000000002';
const FOREIGN = '33333333-aaaa-4bbb-8ccc-000000000003';

try {
  const base = tmpDir('kit-tasks-');
  const transcripts = tmpDir('kit-transcripts-');
  process.env.CLAUDE_KIT_TASKS_BASE = base;
  process.env.CLAUDE_KIT_TRANSCRIPTS_BASE = transcripts;
  const env = { CLAUDE_KIT_TASKS_BASE: base, CLAUDE_KIT_TRANSCRIPTS_BASE: transcripts };
  const d = adopted(false);
  const top = git(['rev-parse', '--show-toplevel'], d).trim();
  const project = projectSlug(top);
  const shell = (dir, id) => {
    mkdirSync(dir, { recursive: true });
    const f = join(dir, `${id}.output`);
    writeFileSync(f, 'compiling...\n');
    const t = (Date.now() - AGE_MIN * MIN) / 1000;
    utimesSync(f, t, t);
  };
  const own = join(base, HASH, SESSION, 'tasks');
  const sibling = join(base, HASH, SIBLING, 'tasks');
  const foreign = join(base, FOREIGN_HASH, FOREIGN, 'tasks');
  const slugDir = join(base, project, SESSION, 'tasks');
  shell(own, 'bhash0001');
  shell(sibling, 'bhash0001');
  shell(foreign, 'bhash0001');
  shell(foreign, 'bforn0002');
  shell(slugDir, 'bslug0003');
  mkdirSync(join(transcripts, project), { recursive: true });
  for (const s of [SESSION, SIBLING]) writeFileSync(join(transcripts, project, `${s}.jsonl`), '');

  const mine = orphanShells({ project, session: SESSION, ids: ['bhash0001'] });
  ok('the session id finds its shell in the hashed project folder', mine.length === 1 && mine[0].file === join(own, 'bhash0001.output') && mine[0].session === SESSION);
  ok('negative: the same task id under a sibling session or another project is never listed for this session', !orphanShells({ project, session: SESSION }).some((o) => o.session !== SESSION));
  const wide = orphanShells({ project });
  ok('the project-wide list finds the hashed folders of the project\'s own sessions', wide.some((o) => o.session === SESSION && o.id === 'bhash0001') && wide.some((o) => o.session === SIBLING));
  ok('negative: a hashed folder whose session belongs to no transcript of this project is never listed', !wide.some((o) => o.session === FOREIGN || o.id === 'bforn0002'));
  ok('the slug-named folder is still read', wide.some((o) => o.id === 'bslug0003'));
  ok('only a row from the slug-named folder reaches the kill', killable(wide).length > 0 && killable(wide).every((o) => o.id === 'bslug0003'));

  const contract = JSON.stringify({ type: 'user', message: { role: 'user', content: 'Deliver your report through SubagentHandback.' } });
  const start = JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 'tu1', name: 'Bash', input: { command: 'cargo test --release -p pits-core --test parity', run_in_background: true } }] } });
  const started = JSON.stringify({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'tu1', content: 'Command running in background with ID: bhash0001' }] } });
  const handback = JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 'tu2', name: 'SubagentHandback', input: { message: 'report' } }] } });
  const write = (name, rows) => {
    const f = join(transcripts, `${name}.jsonl`);
    writeFileSync(f, rows.join('\n'));
    return f;
  };
  const stop = (agent, transcript) => hook('agent-roster.mjs', { hook_event_name: 'SubagentStop', agent_id: agent, session_id: SESSION, agent_transcript_path: transcript }, d, env);
  const row = (agent) => readAgents(top).find((r) => r.id === agent) || {};

  const waiting = stop('agtwait', write('waiting', [contract, start, started]));
  ok('a stop that only waits for its own running shell reports nothing', !/ENDED WITH/.test(waiting.out) && waiting.code === 0);
  ok('the waiting agent\'s roster row carries no orphan shells', !row('agtwait').orphan_shells && !row('agtwait').killed_shells);

  const finished = stop('agtdone', write('finished', [contract, start, started, handback]));
  ok('a handed-back agent\'s never-exited shell is reported', /ENDED WITH 1 LIVE BACKGROUND TASK/.test(finished.out) && /ORPHAN SHELLS: bhash0001 \d+m cargo test/.test(finished.out));
  ok('the report is kept on the roster row', JSON.stringify(row('agtdone').orphan_shells) === JSON.stringify(['bhash0001']));
  ok('negative: a row found by session id is never killed', !/KILLED ORPHAN SHELL/.test(finished.out) && !row('agtdone').killed_shells);

  const plain = stop('agtplain', write('plain', [start, started]));
  ok('an agent with no hand-back instruction has finished at its stop, so its shell is reported', /ORPHAN SHELLS: bhash0001/.test(plain.out));
} finally {
  cleanup();
}
done();
