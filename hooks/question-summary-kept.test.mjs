// question-summary-kept (KIT-T2034): the PreToolUse question gate refuses a questionnaire with no kept dry-run summary of the brief
// length for the same questions, with the fix "add a summary field to the draft and dry-run it"; the refused-draft file then lets
// one rewrite (summary written into the saved draft, dry run, resend) pass every check.
// Run: node hooks/question-summary-kept.test.mjs

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, hook, project, reporter, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, question } from './question-gates-fixture.mjs';
import { keptSummaryProblem } from './lib/question-summary-kept.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-summary-kept');
const REFUSED = 2;
const state = tmpDir('summary-kept-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const env = { CLAUDE_KIT_TURN_STATE: state };

const capture = async (args, cwd) => {
  let out = '';
  const code = await runGates(args, { root: cwd, cwd, out: { write: (s) => { out += s; } }, err: { write: (s) => { out += s; } } });
  return { code, out };
};
const live = (root, questions, id) => hook('question-gates.mjs', { hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', tool_use_id: id, tool_input: { questions } }, root, env);

try {
  const root = project('KEPT');
  const dir = tmpDir('summary-kept-tx-');
  const questions = [question('Which approach should the streaming overlay take for the harbour scene?', 'Overlay')];

  const bare = live(root, questions, 'toolu_kept_1');
  ok('a questionnaire that passes every other gate is refused when no summary is kept', bare.code === REFUSED && /== question-summary-kept ==/.test(bare.out), bare.out.slice(0, 500));
  ok('the refusal gives the one fix: a summary field in the draft, dry-run', /add a "summary" field to the draft/.test(bare.out) && /q gates question --draft/.test(bare.out));
  ok('the refusal says the summary must be at least the brief length', /at least 40 words/.test(bare.out));

  const saved = (bare.out.match(/saved as (\S+?\.json)/) || [])[1] || '';
  ok('the refusal saved the call as a draft with a summary slot', Boolean(saved) && JSON.parse(readFileSync(saved, 'utf8')).questions[0].header === 'Overlay');
  const slotRun = await capture(['question', '--draft', saved], root);
  ok('the dry run of the saved draft still refuses until the slot holds a real summary', slotRun.code === REFUSED && /summary above the call/.test(slotRun.out), slotRun.out.slice(-400));

  const draft = JSON.parse(readFileSync(saved, 'utf8'));
  writeFileSync(saved, JSON.stringify({ ...draft, summary: LONG_SUMMARY }));
  const rewritten = await capture(['question', '--draft', saved], root);
  ok('one rewrite of the saved draft (the summary written in) passes the dry run', rewritten.code === 0 && /PASS/.test(rewritten.out), rewritten.out.slice(-400));
  const resent = live(root, questions, 'toolu_kept_2');
  ok('the resend with the same questions passes every check and shows the kept summary above the dialog', resent.code === 0 && /systemMessage/.test(resent.out) && resent.out.includes(LONG_SUMMARY), resent.out.slice(0, 400));

  const changed = [question('Which approach should the streaming overlay take for the harbour scene now?', 'Overlay')];
  ok('a changed question line needs a new dry run', live(root, changed, 'toolu_kept_3').code === REFUSED);

  ok('keptSummaryProblem names the word count of a kept summary that is too short', /has 5 words/.test(keptSummaryProblem(questions, 'one two three four five')));
  ok('keptSummaryProblem passes a kept summary of the brief length', keptSummaryProblem(questions, LONG_SUMMARY) === '');
  const cranes = [question('Which colour should the harbour cranes be painted this week?', 'Cranes')];
  for (const [form, value] of [['a bare questions array', cranes], ['an object with no summary field', { questions: cranes }]]) {
    const file = join(dir, 'no-summary.json');
    writeFileSync(file, JSON.stringify(value));
    const run = await capture(['question', '--draft', file], root);
    ok(`the dry run fails ${form} as the live call would, never PASS`, run.code === REFUSED && /== question-summary-kept ==/.test(run.out) && !/^PASS:/m.test(run.out), run.out.slice(-500));
  }
} finally {
  cleanup();
}
done();
