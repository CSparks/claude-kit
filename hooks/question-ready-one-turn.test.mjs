#!/usr/bin/env node
// question-ready-one-turn.test.mjs — KIT-T1665: question-ready refused a questionnaire as "exploring", the reply then ended with
// the follow-up choice in prose and prose-ask refused the Stop: no compliant path in one turn was named. The block now names
// it (the prose answer above a tool call other than the questionnaire, then the questionnaire), and the path it names passes
// both gates: question-ready reads that prose before the call, and prose-ask exempts the turn once the questionnaire reached him.
// Run: node hooks/question-ready-one-turn.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('question-ready-one-turn');
const HIS_QUESTION = 'Is the CR-78 sampleset missing the toms?';
const ANSWER = 'Yes: the CR-78 sampleset ships kick, snare, hats, cymbal, cowbell, guiro, maracas, tambourine and claves, and no tom samples, so the tom lanes of that kit play nothing today.';
const QUESTIONS = [{ question: 'Should the CR-78 tom lanes fall back to the 808 toms until the toms are sampled?', header: 'CR-78 toms', multiSelect: false,
  options: [{ label: '(Recommended) Fall back to 808 toms', description: 'the lanes sound now' }, { label: 'Leave them silent', description: 'wait for real samples' }] }];
const DRY_RUN = { type: 'tool_use', id: 'toolu_draft', name: 'Bash', input: { command: 'q gates question --draft draft.json' } };
const ASK = (id) => ({ type: 'tool_use', id, name: 'AskUserQuestion', input: { questions: QUESTIONS } });

const dir = tmpDir('question-ready-one-turn-');
const repo = adopted(false);
let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const transcript = (...lines) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, [entry('user', HIS_QUESTION), ...lines].join('\n'));
  return file;
};
const ready = (file) => hook('question-brief-gate.mjs', { tool_name: 'AskUserQuestion', tool_input: { questions: QUESTIONS }, transcript_path: file }, repo);
// prose-ask blocks a distinct sentence once per session id and keeps that record in the OS temp dir (block-once.mjs): a session id
// that repeats across runs reads as a repeat and passes, so each run uses its own.
const RUN = `${process.pid}-${Date.now()}`;
const stop = (file, closing) => hook('prose-ask-gate.mjs', { hook_event_name: 'Stop', session_id: `s${n}-${RUN}`, transcript_path: file, last_assistant_message: closing }, repo);

try {
  const blocked = ready(transcript());
  ok('his bare question still blocks the questionnaire as exploring', blocked.code === 2 && blocked.out.includes('- exploring:'));
  ok('the block names the one-turn path: prose answer above another tool call, then the questionnaire', blocked.out.includes('KIT-T1665')
    && blocked.out.includes('above a tool call other than the') && blocked.out.includes('q gates question --draft') && blocked.out.includes('prose-ask'));

  const answeredFirst = transcript(entry('assistant', [{ type: 'text', text: ANSWER }, DRY_RUN]), entry('user', [{ type: 'tool_result', tool_use_id: DRY_RUN.id, content: 'PASS' }]));
  ok('the named path passes question-ready: the answer above the dry run is on disk before the call', ready(answeredFirst).code === 0);

  const reached = transcript(entry('assistant', [{ type: 'text', text: ANSWER }, DRY_RUN]), entry('user', [{ type: 'tool_result', tool_use_id: DRY_RUN.id, content: 'PASS' }]),
    entry('assistant', [ASK('toolu_ask')]), entry('user', [{ type: 'tool_result', tool_use_id: 'toolu_ask', content: 'Fall back to 808 toms' }]));
  ok('the named path passes prose-ask: the questionnaire reached him this turn', stop(reached, 'Which one is it, the fallback or silence?').code === 0);
  ok('control: ending the turn on the choice in prose with no questionnaire is still refused', stop(transcript(entry('assistant', [{ type: 'text', text: ANSWER }])), `${ANSWER} Which one is it, the fallback or silence?`).code === 2);
} finally {
  cleanup();
}
done();
