// process-failure-dispatch (KIT-D168): a process-failure capture, or a process failure a gate filed itself (KIT-T1742),
// with no Agent, Task or SendMessage call in the turn blocks the stop once. Run: node hooks/process-failure-dispatch.test.mjs

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { HOOKS, adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { TRIAGE_LINE } from './lib/block-triage.mjs';
import { recordFiling } from './lib/process-failure-filings.mjs';
import { auditAsk } from './question-audit-harness.mjs';
import { SHORT_QUESTIONS } from './question-brief-real-fixtures.mjs';

const { ok, done } = reporter('process-failure-dispatch');
const GATE = 'process-failure-dispatch.mjs';
const RUN = `${process.pid}-${Date.now()}`;
const dir = tmpDir('process-failure-dispatch-');
const CAPTURE = 'cap bug "process failure 2026-11-13: a ready decision was left in prose" --project claude-kit';

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const toolUse = (id, name, input) => entry('assistant', [{ type: 'tool_use', id, name, input }]);
const toolResult = (id, content = 'ok') => entry('user', [{ type: 'tool_result', tool_use_id: id, content }]);
const bash = (command, id) => [toolUse(id, 'Bash', { command }), toolResult(id)];
const transcript = (...calls) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, [entry('user', 'Go.'), ...calls.flat(), entry('assistant', [{ type: 'text', text: 'Captured.' }])].join('\n'));
  return file;
};

try {
  const d = adopted(false);
  let s = 0;
  const stop = (file, extra = {}) => hook(GATE, { hook_event_name: 'Stop', session_id: `s${RUN}-${s++}`, transcript_path: file, ...extra }, d);
  const dispatch = (id, name = 'Agent') => [toolUse(id, name, { prompt: 'fix the cause' }), toolResult(id)];

  const bare = stop(transcript(bash(CAPTURE, 'toolu_A')));
  ok('a process-failure cap with no dispatch blocks and names the capture', bare.code === 2 && bare.out.includes('process failure 2026-11-13') && bare.out.includes('KIT-D168'));
  ok('the block carries the check id, both exclusion surfaces and the triage line', bare.out.includes('id: process-failure-dispatch') && bare.out.includes('.claude-kit-ignore.yaml') && bare.out.includes(TRIAGE_LINE));
  ok('a `t new` ticket naming a process failure blocks too', stop(transcript(bash('t new bug "Process failure: the gate missed it"', 'toolu_B'))).code === 2);

  const sid = `repeat-${RUN}`;
  const file = transcript(bash(CAPTURE, 'toolu_C'));
  const first = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  const second = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  ok('the same capture blocks once per session', first.code === 2 && second.code === 0);

  ok('negative control: an Agent dispatch in the turn passes', stop(transcript(bash(CAPTURE, 'toolu_D'), dispatch('toolu_E'))).code === 0);
  ok('negative control: a SendMessage to the standing agent passes', stop(transcript(bash(CAPTURE, 'toolu_F'), dispatch('toolu_G', 'SendMessage'))).code === 0);
  ok('control: a denied dispatch does not count', stop(transcript(bash(CAPTURE, 'toolu_H'), [toolUse('toolu_I', 'Agent', {}), toolResult('toolu_I', 'PreToolUse:Agent hook error: [x]: blocked')])).code === 2);
  ok('negative control: an ordinary bug capture passes', stop(transcript(bash('cap bug "q misses a flag" --project claude-kit', 'toolu_J'))).code === 0);
  ok('negative control: a subagent is exempt', stop(transcript(bash(CAPTURE, 'toolu_K')), { agent_id: 'a1b2c3d4e5f6a7b8c' }).code === 0);
  ok('negative control: stop_hook_active allows', stop(transcript(bash(CAPTURE, 'toolu_L')), { stop_hook_active: true }).code === 0);
  ok('fail-open on a missing transcript', stop('/no/such/file.jsonl').code === 0);
  ok('wired into the Stop list', JSON.parse(readFileSync(join(HOOKS, 'hooks.json'), 'utf8')).hooks.Stop.some((e) => e.hooks.some((h) => h.command.includes(GATE))));

  const state = tmpDir('pfd-state-');
  process.env.CLAUDE_KIT_REAP_STAMP_DIR = state;
  const env = { CLAUDE_KIT_REAP_STAMP_DIR: state };
  const stopIn = (session, file) => hook(GATE, { hook_event_name: 'Stop', session_id: session, transcript_path: file }, d, env);
  const quiet = () => transcript(bash('git status', `toolu_q${n}`));

  const filedSid = `filed-${RUN}`;
  recordFiling({ session: filedSid, gate: 'question-brief', id: 'KIT-T9001' });
  const filedBlock = stopIn(filedSid, quiet());
  ok('KIT-T1742: a process failure a gate filed, with no dispatch, blocks and names the gate and the ticket', filedBlock.code === 2 && filedBlock.out.includes('filed by a gate') && filedBlock.out.includes('question-brief filed KIT-T9001') && filedBlock.out.includes('KIT-D168'), filedBlock.out);
  ok('KIT-T1742: the same filing blocks once', stopIn(filedSid, quiet()).code === 0);
  ok('KIT-T1742: a filing in another session does not block this one', stopIn(`other-${RUN}`, quiet()).code === 0);

  const settledSid = `settled-${RUN}`;
  recordFiling({ session: settledSid, gate: 'prose-ask', id: 'KIT-T9002' });
  ok('KIT-T1742: a dispatch in the turn passes the stop', stopIn(settledSid, transcript(dispatch('toolu_S1'))).code === 0);
  ok('KIT-T1742: the dispatch settles the filing, a later turn with no dispatch passes', stopIn(settledSid, quiet()).code === 0);
  recordFiling({ session: settledSid, gate: 'prose-ask', id: 'KIT-T9002', now: Date.now() + 1 });
  ok('KIT-T1742: a new filing after the settle blocks again', stopIn(settledSid, quiet()).code === 2);

  const store = tmpDir('pfd-store-');
  mkdirSync(join(store, '.ai', 'tickets'), { recursive: true });
  writeFileSync(join(store, '.ai', 'config.yml'), 'ids:\n  key: "KIT"\nuat:\n  default: manual\n');
  const auditSid = `audit-${RUN}`;
  const askFile = join(dir, `ask-${RUN}.jsonl`);
  writeFileSync(askFile, [entry('user', 'Go.'), entry('assistant', [{ type: 'text', text: 'Two levers.' }]), toolUse('toolu_ASK', 'AskUserQuestion', { questions: SHORT_QUESTIONS }), toolResult('toolu_ASK', 'answered')].join('\n'));
  const audited = auditAsk({ tool_name: 'AskUserQuestion', tool_use_id: 'toolu_ASK', session_id: auditSid, tool_input: { questions: SHORT_QUESTIONS }, transcript_path: askFile }, d, { ...env, CLAUDE_KIT_BUG_STORE: store });
  const afterAudit = stopIn(auditSid, askFile);
  ok('KIT-T1742: end to end, a thin summary the question-brief audit files blocks the stop of a turn with no dispatch', audited.code === 2 && afterAudit.code === 2 && afterAudit.out.includes('question-brief filed KIT-'), afterAudit.out);
} finally {
  cleanup();
}

done();
